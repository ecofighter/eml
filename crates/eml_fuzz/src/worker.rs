//! コンパイルして動かすプロセスと、それを監視する側。ワーカーは、標準入力の1行を1つの要求 (`seed S I`か
//! `text ESCAPED`) として受け、`program SHAPES TEXT` (`seed`の後)、`stage NAME`、`done SHAPES KEY DETAIL`の行で答え
//! る。落ちたこと、終わらないこと、メモリを使い尽くすことは、最後の`stage`を知っている監視する側が見つける。

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use crate::choice::Choices;
use crate::generate;
use crate::run::{Report, check, general, guarded, remember_panics};

/// 遅い機械で、仕事を抑えたプログラムのうちいちばん遅いものにも足りる長さ。
const PATIENCE: Duration = Duration::from_secs(60);

/// ワーカーが持ってよい大きさ。4つがCIの機械のメモリに収まる。
const MEMORY: u64 = 3 << 30;

/// ワーカーは、この数のプログラムの後と、runの報告の後に起こし直す。速いモードの静かな誤りの跡を残さないためである。
const BATCH: usize = 100;

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                other => other.unwrap_or('\\'),
            },
            c => c,
        });
    }
    out
}

/// ワーカーのプロセス。標準入力が終わるまで答える。
pub fn serve() {
    remember_panics();
    let say = |line: String| {
        let mut stdout = std::io::stdout().lock();
        writeln!(stdout, "{line}").unwrap();
        stdout.flush().unwrap();
    };
    let list = |shapes: BTreeSet<&str>| shapes.into_iter().collect::<Vec<_>>().join(",");
    for line in std::io::stdin().lines() {
        let line = line.unwrap();
        let (kind, rest) = line.split_once(' ').expect("a request");
        let made = match kind {
            "text" => Ok(unescape(rest)),
            _ => guarded(|| {
                let (seed, index) = rest.split_once(' ').expect("`seed S I`");
                let mut choices = Choices::new(seed.parse().unwrap(), index.parse().unwrap());
                let program = generate::program(&mut choices);
                say(format!(
                    "program {}\t{}",
                    list(program.shapes),
                    escape(&program.text)
                ));
                program.text
            }),
        };
        let mut shapes = BTreeSet::new();
        let result = match made {
            Ok(text) => {
                let mut stage = |stage: &str| {
                    eprintln!("stage {stage}");
                    say(format!("stage {stage}"));
                };
                check(&text, &mut stage, &mut shapes)
            }
            Err(panic) => Err(Report {
                key: format!("the generator {}", general(&panic)),
                text: panic,
            }),
        };
        let shapes = list(shapes);
        let (key, text) = result.map_or_else(|r| (r.key, r.text), |()| Default::default());
        say(format!(
            "done {shapes}\t{}\t{}",
            escape(&key),
            escape(&text)
        ));
    }
}

pub enum Request<'a> {
    Seed(u64, u64),
    Text(&'a str),
}

#[derive(Default)]
pub struct Answer {
    /// `Request::Seed`でワーカーが作ったプログラム。
    pub program: String,
    pub shapes: Vec<String>,
    pub report: Option<Report>,
    /// 報告があるとき、同じワーカーがその前に受けた要求。
    pub before: Vec<String>,
}

pub struct Watched {
    child: Child,
    lines: Receiver<String>,
    asked: Vec<String>,
}

fn spawn() -> (Child, Receiver<String>) {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .arg("worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (send, lines) = channel();
    let forward = |from: Box<dyn Read + Send>, head: &'static str, to: Sender<String>| {
        std::thread::spawn(move || {
            for line in BufReader::new(from).lines().map_while(Result::ok) {
                if to.send(format!("{head}{line}")).is_err() {
                    break;
                }
            }
        });
    };
    forward(Box::new(child.stdout.take().unwrap()), "", send.clone());
    forward(Box::new(child.stderr.take().unwrap()), "stderr ", send);
    (child, lines)
}

impl Watched {
    pub fn start() -> Watched {
        let (child, lines) = spawn();
        Watched {
            child,
            lines,
            asked: Vec::new(),
        }
    }

    fn renew(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        (self.child, self.lines) = spawn();
        self.asked.clear();
    }

    /// ワーカーが上限より多く持っているか。`/proc`のない所では、いつも偽である。
    fn too_big(&self) -> bool {
        let path = format!("/proc/{}/status", self.child.id());
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let resident = text.lines().find_map(|line| line.strip_prefix("VmRSS:"));
        let kib = resident.and_then(|text| text.trim().strip_suffix(" kB")?.parse::<u64>().ok());
        kib.unwrap_or(0) * 1024 > MEMORY
    }

    pub fn ask(&mut self, request: Request) -> Answer {
        if self.asked.len() >= BATCH {
            self.renew();
        }
        let request = match request {
            Request::Seed(seed, index) => format!("seed {seed} {index}"),
            Request::Text(text) => format!("text {}", escape(text)),
        };
        // ワーカーがもういなければ、下で分かる
        let _ = writeln!(self.child.stdin.as_mut().unwrap(), "{request}");
        self.asked.push(request);
        let mut answer = Answer::default();
        let (mut stage, mut said) = (String::from("the generator"), String::new());
        let mut since = Instant::now();
        let lost = loop {
            let received = self.lines.recv_timeout(Duration::from_millis(500));
            // 標準エラーに書き続けるワーカーも、ここで止まる
            if since.elapsed() > PATIENCE {
                break "endless".into();
            }
            if self.too_big() {
                break "out of memory".into();
            }
            let line = match received {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    break format!("crash ({})", self.child.wait().unwrap());
                }
            };
            let (kind, rest) = line.split_once(' ').unwrap_or((&line, ""));
            let mut parts = rest.split('\t');
            let mut part = || unescape(parts.next().unwrap_or_default());
            match kind {
                "program" => {
                    answer.shapes = part().split(',').map(String::from).collect();
                    answer.program = part();
                }
                "stage" => (stage, since) = (rest.into(), Instant::now()),
                "done" => {
                    answer.shapes.extend(part().split(',').map(String::from));
                    let (key, text) = (part(), part());
                    answer.report = (!key.is_empty()).then_some(Report { key, text });
                    if answer.report.is_some() {
                        answer.before = self.asked[..self.asked.len() - 1].to_vec();
                        if stage != "compile" {
                            self.renew();
                        }
                    }
                    return answer;
                }
                _ => said += &(rest.to_string() + "\n"),
            }
        };
        answer.before = self.asked[..self.asked.len() - 1].to_vec();
        self.renew();
        let short = stage.split(" workers").next().unwrap();
        // プロセスを落としたpanicは、文言の1行目までで分ける。前の`stage`のpanicは、落とした原因でない
        let last = &said[said.rfind("\nstage ").unwrap_or(0)..];
        let panic = last.find("panicked at").map_or(String::new(), |at| {
            let lines: Vec<&str> = last[at..].lines().take(2).collect();
            format!(": {}", general(&lines.join(" ")))
        });
        answer.report = Some(Report {
            key: format!("{lost} in {short}{panic}"),
            text: format!("{lost} in {stage}\n{said}"),
        });
        answer
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
