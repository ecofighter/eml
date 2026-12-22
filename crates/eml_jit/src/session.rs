//! コードを追記するエンジンのセッション。JITのマシン1つと、runをまたいで生きるヒープ1つを、呼ぶスレッドの上で持つ
//! (docs/spec/native.mdの「セッション」)。
#![allow(unsafe_code)]

use eml_cabi::Linked;
use eml_lir::Trusted;
use eml_runtime::image::Census;
use eml_runtime::{Finished, HostRef, RunConfig, RuntimeError, Seat};

use crate::jit::{LoadError, Loaded, NativeMachine, SessionHeap, Symbol};
use eml_native::Origins;

/// セッション。どのrunも合わせた席の1つのworkerで動き、呼ぶスレッドがworker 0である。runの終わりにヒープをどうするかは
/// `eml_runtime::session`の表が決める。
pub struct NativeSession {
    // 欄は書いた順に落ちる。ヒープはマシンのコードの領域より先に落ちるので、ヒープの物体の破棄処理が動く間、コードと
    // データはまだある (docs/spec/native.mdの「セッション」)
    heap: SessionHeap,
    machine: NativeMachine,
}

impl NativeSession {
    /// `config`のセッション。席はいつも合わせた席で、`main_park`は使わない。ヒープと時計はここで作る。
    pub fn new(config: &RunConfig, host: HostRef) -> NativeSession {
        let mut config = config.clone();
        config.seat = Seat::Merged;
        config.main_park = None;
        NativeSession {
            heap: SessionHeap::new(&config, host.clone()),
            machine: NativeMachine::for_session(&config, host),
        }
    }

    /// `program`をマシンに追記し、新しく定義した値の読み込み時の値をセッションのヒープに作る。マシンは、すでにある名前の
    /// ものを定義し直さず、まだない名前のものだけを足す。何も書く前に断った誤り (下ろしの確かめの誤り、
    /// `LinkMismatch`、`CMismatch`) の後は、マシンもヒープも元のままで、後の`extend`もできる。書き始めた後の誤りの後と、ヒープを失った
    /// 後は、`extend`は`LoadError::Unusable`を返す。値を作れなければヒープを落とし、`LoadError::Heap`を返す
    /// (docs/spec/lir.mdの「追記」、docs/spec/native.mdの「セッション」)。
    ///
    /// # Safety
    /// P2 (docs/spec/lir.mdの「エンジンの約束」)。
    pub unsafe fn extend(
        &mut self,
        program: &Trusted,
        linked: &Linked,
    ) -> Result<Loaded, LoadError> {
        if !self.heap.has_heap() {
            return Err(LoadError::Unusable);
        }
        let (loaded, origins) = self.machine.append(program, linked)?;
        let image = *self.machine.image().expect("a program is loaded");
        // SAFETY: `image`の表は、この追記がマシンのmoduleに読み取り専用の物として定義したもので、マシンが終わるまで動かず
        // 変わらず、どの`Str`もUTF-8の文字列を指す。ヒープはマシンより先に落ちるので、セッションのどのrunの間も表は生きている。どのデータの
        // slotも、この追記が値ごとに1つ新しく定義した8バイトにそろえた書ける語で、書くのはここの1回だけである。
        // すでにある名前の値は定義し直さないので、この`Image`の行にない。セッションのrunはslotを書かず、マシンの1回の
        // run (`NativeMachine::run`) はセッションの外から呼べない。`&mut self`なので、書く間に動くrunはない
        let attached = unsafe { self.heap.attach(&image) };
        attached.map_err(|error| LoadError::Heap(error.to_string()))?;
        self.machine.keep_origins(origins);
        Ok(loaded)
    }

    /// 読み込んだプログラムを、セッションのヒープの上で実行する。始めの関数があればそれを引数なしで呼び、その結果を入口に
    /// 渡す。なければ入口を引数なしで呼ぶ。ほかのマシンが返した`loaded`、引数の数の合わない入口、小さすぎる呼ぶスレッドの
    /// スタックは、何も実行せずに内部の誤りで断り、セッションは使い続けられる。runの後でヒープを失えば、`is_usable`は
    /// 偽になり、その後のrunは断られる (docs/spec/native.mdの「セッション」)。
    pub fn run(&mut self, loaded: Loaded) -> Result<Finished, RuntimeError> {
        // SAFETY: 写す文字の数を渡さないので、P4の約束は要らない
        unsafe { self.enter(loaded, None) }.map(|(finished, _)| finished)
    }

    /// `run`と同じく実行し、入口の結果の文字列の先頭`max_chars`文字を写して返す。写すのは入口が戻ったときだけで、
    /// `exit`で終わったrunは`None`を返す。結果を数える語で返さない入口は、何も実行せずに内部の誤りで断り、セッションは
    /// 使い続けられる (docs/spec/native.mdの「セッション」)。
    ///
    /// # Safety
    /// P4 (docs/spec/lir.mdの「エンジンの約束」)。
    pub unsafe fn run_shown(
        &mut self,
        loaded: Loaded,
        max_chars: usize,
    ) -> Result<(Finished, Option<String>), RuntimeError> {
        // SAFETY: 呼ぶ側がP4を約束する
        unsafe { self.enter(loaded, Some(max_chars)) }
    }

    /// `run`と`run_shown`の本体。
    ///
    /// # Safety
    /// `shown`が`Some`なら、P4。
    unsafe fn enter(
        &mut self,
        loaded: Loaded,
        shown: Option<usize>,
    ) -> Result<(Finished, Option<String>), RuntimeError> {
        let doors = self.machine.prepare(loaded)?;
        let mut argv = vec![0u64; doors.argv as usize];
        let entrances = doors.entrances(argv.as_mut_ptr(), shown);
        let (loads, config, host) = (
            self.machine.loads(),
            self.machine.config(),
            self.machine.host().clone(),
        );
        // SAFETY: `loads`の`Image`の表はマシンのmoduleのもので、呼び出しの間生きていて変わらず、どの`Str`もUTF-8の
        // 文字列を指す。
        // どのslotも、このセッションの`extend`が`Session::attach`で書いた。`&mut self`なので、同じslotを使うrunは
        // 重ならない。どの`Door`も、`load`に渡した`Trusted`のプログラムからコンパイルした関数と、その種類の並びの
        // thunkで、下ろしが数と形を確かめ、読み込みの根の`App`に書いた (`NativeMachine::run`と同じ)。`Trusted`の前提は作った側が約束し、
        // 前のrunが根に残した値をこのプログラムが書いたときの型のまま読むことは、`extend`の約束P2による。`argv`は
        // `main`と`root_result`の関数の引数と結果ごとにslotを持ち、少なくとも1語である。Cの行は`load`が`Linked::fits`で
        // 宣言と比べた`Linked`のもので、プロセスが終わるまで有効なコードを指す (`run`のK-5)。`entrances`のthunkと、コードが
        // 呼ぶエントリは、ヒープと同じモードのものである。`new`が1つの設定からヒープ (`SessionHeap::new`) とマシンを
        // 作り、どちらも設定の`mode`でモードを選ぶので、マシンの下ろし方と引くエントリの表はヒープのモードに合う。
        // `shown`があれば、入口が数える語で返す結果は文字列である (呼ぶ側の約束P4)。数える語で返さない入口は、
        // `Session::run`が何も動かす前に断る
        let ran = unsafe { self.heap.run(loads, &entrances, config, host) };
        // 記号と出どころの表はマシンが持つので、バックトレースはここで解く (docs/spec/native.mdの「バックトレース」)
        ran.map_err(|mut error| {
            self.machine.resolve(&mut error);
            error
        })
    }

    /// セッションがヒープを持ち、マシンが使えるか。偽なら、その後のrunは断られる。
    pub fn is_usable(&self) -> bool {
        self.heap.has_heap() && !self.machine.is_spent()
    }

    /// マシンが定義した関数とthunkの記号。プロファイラとスタックをたどる道具のためにある。
    pub fn symbols(&self) -> &[Symbol] {
        self.machine.symbols()
    }

    /// 追記ごとの出どころの表 (`NativeMachine::origins`)。
    pub fn origins(&self) -> &[Origins] {
        self.machine.origins()
    }

    /// セッションを閉じる。ヒープがあれば根を手放し、1回のrunの終わりと同じ検査をしてから、ヒープを落とす。
    /// その後でマシンを閉じ、コードの領域を返す。検査モードは漏れを、速いモードは`census`が`Census::Check`なら
    /// censusを確かめる。
    pub fn close(self, census: Census) -> Result<(), RuntimeError> {
        let NativeSession { heap, machine } = self;
        let closed = heap.close(census);
        machine.close();
        closed
    }
}
