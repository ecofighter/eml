mod record;
// 本当のシグナルで採取するテストは、samplerのあるプロファイル用のビルドのunixにだけある。Miriはシグナルを届けない
#[cfg(all(unix, eml_prof, not(miri)))]
mod signal;
// Miriの分離はファイルの読みを断るので、ソースを読む走査はMiriで流さない
#[cfg(not(miri))]
mod trust;
#[cfg(all(eml_prof, any(not(unix), miri)))]
mod unsupported;
