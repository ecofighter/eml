//! workerのループが動かすもの。エンジンが入る項である (docs/spec/scheduler.mdの「もの」)。

use eml_heap::Word;

use crate::cells::CellRef;
pub use crate::cells::End;

/// 根の項。worker 0が動かす。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Root {
    /// `main`。runの最初の項である。
    Main,
    /// 根のスコープが閉じた後の項。`main`が根のスコープを置いたrunの最後の項である。
    Result,
}

/// タスクの項の始め方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// タスクを始める。項の語はタスクの閉包である。エンジンは`Registry::started`を呼び、閉包を動かす前に、それが返すID
    /// から閉包を移し戻す (docs/spec/scheduler.mdの「workerのループ」)。
    Start,
    /// 待っていたタスクを`wake`で再開する。項の語は継続である。`wake`は`cells`が積んだ起こしである。エンジンはそれを
    /// `Registry::resumed`に渡し、その呼び出しが返す起こしを届ける。
    Resume { wake: i64 },
    /// driverの操作を待っていたタスクを、`wake`と記録の番号`op`で再開する。項の語は継続である。`wake`は`Resume`と同じ
    /// く`Registry::resumed`に渡し、その呼び出しが返す起こしを届ける。
    ResumeIo { wake: i64, op: i64 },
}

/// タスクの項。`worker`はタスクの論理的なIDで、項はその下で動く。`word`は項が参照を1つ持つ語である。
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub cell: CellRef,
    pub worker: u32,
    pub kind: EntryKind,
    pub word: Word,
}

/// 仕事の項を閉じるときに、ループが仕事の終わりをどうするか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
    /// `par`の右の子。ループは終わりに印を付けずに、それを`Notice::Joined`として親のworkerである`worker`に送る
    /// (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    Join { worker: u32 },
    /// `compute`の仕事。終わりは`cells::finish_job`でこの仕事のセルに行く。
    Cell(CellRef),
}

/// まだ始めていない仕事。開いた一覧か、forkしたworkerのdeckのセルの中にだけあり、workerがそこから取る。仕事を運ぶ知らせ
/// はない (docs/spec/scheduler.mdの「仕事の一覧」)。`Clone`でないので、1回だけ動く。
#[derive(Debug, PartialEq, Eq)]
pub struct Job {
    /// 仕事の閉包で、`id`への印が付いている。仕事はその参照を1つ持つ。
    pub g: Marked,
    /// 仕事が動く論理的なID。
    pub id: u32,
    /// エンジンが仕事のコードを見つける所。スケジューラは読まない。
    pub site: u64,
    pub done: Done,
}

// deckのセルは中身を落とさずにrunの終わりに解放されるので、仕事は落とすときに何もしない。runが致命的に終わったときに
// セルに残る仕事も、何も漏らさない (docs/spec/scheduler.mdの「runの終わり」)
const _: () = assert!(!std::mem::needs_drop::<Job>());

/// `Exec::enter`が終わりか次の待ちまで動かす、1つの項。
#[derive(Debug, PartialEq, Eq)]
pub enum Item {
    Root(Root),
    Entry(Entry),
    /// workerが取った仕事。項は`Job.id`の下で動き、`WorkerCore::set_end`で終わりを置く。
    Job(Job),
}

/// workerの間を移る語。作り方はどれも、語を渡せる形にした`share`を名指す (docs/spec/scheduler.mdの「信頼の一覧」の
/// SM-6)。
#[derive(Debug, PartialEq, Eq)]
pub struct Marked(Word);

impl Marked {
    /// 置いたタスクの閉包。`cells::Registry::start`は、`Post::place`を呼ぶ前にそれをタスクの論理的なIDへ`share`した。
    ///
    /// # Safety
    /// `word`は`cells`が`Post::place`に渡した閉包で、呼ぶ側は知らせが持つ1つの参照を持つ (docs/spec/scheduler.mdの「信頼
    /// の一覧」のSM-6とSM-7)。
    pub(crate) unsafe fn placed(word: Word) -> Marked {
        Marked(word)
    }

    /// `fork::mark`が受け手へ`share`したばかりの語。
    ///
    /// # Safety
    /// これを呼ぶのは`fork::mark`だけで、`word`の`share`が成功した直後であり、呼ぶ側は`word`の参照を1つ持つ
    /// (docs/spec/scheduler.mdの「信頼の一覧」のSM-6)。
    pub(crate) unsafe fn shared(word: Word) -> Marked {
        Marked(word)
    }

    pub fn into_word(self) -> Word {
        self.0
    }
}

/// 1つの参照ごと移ることでworkerの間を渡る終わり。`share`は名指さない。送り手はその参照を持たない
/// (docs/spec/scheduler.mdの「信頼の一覧」のSM-6)。
#[derive(Debug, PartialEq, Eq)]
pub struct Moved(End);

impl Moved {
    /// 取られた右の子の終わり。
    ///
    /// # Safety
    /// これを呼ぶのは`fork::send_back`だけである。`end.word()`は仕事の項が`WorkerCore::set_end`で置いた語で、呼ぶ側は
    /// その1つの参照を持ち、それを`Moved`に渡す。項のworkerは`end.word()`から届くどの局所の物体にも届かず、その語は、
    /// それを受け取るworkerについて`Heap::transfer_back`の`# Safety`を満たす
    /// (docs/spec/scheduler.mdの「信頼の一覧」のSM-5とSM-6)。
    pub(crate) unsafe fn end(end: End) -> Moved {
        Moved(end)
    }

    pub fn into_end(self) -> End {
        self.0
    }
}
