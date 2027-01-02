//! Ctrl-C（と終了の合図）を、動いている自作の解析に伝える。解析は別のプロセスグループで動くので、端末の Ctrl-C は届かない。
//! `fune` だけが終わって解析が残ることのないように、合図を受けたら旗を立て、解析を止めてから終わる。

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::runtime::Runtime;

static REQUESTED: AtomicBool = AtomicBool::new(false);

/// 合図を受けると立つ旗。これを呼んでから後は、Ctrl-C で `fune` がすぐには終わらない。
pub(super) fn requested() -> io::Result<&'static AtomicBool> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    listen(runtime)?;
    Ok(&REQUESTED)
}

#[cfg(unix)]
fn listen(runtime: Runtime) -> io::Result<()> {
    use tokio::signal::unix::{SignalKind, signal};
    // 戻る前に登録しておく（起動した直後の合図を逃さない）
    let (mut interrupt, mut terminate) = {
        let _guard = runtime.enter();
        (
            signal(SignalKind::interrupt())?,
            signal(SignalKind::terminate())?,
        )
    };
    std::thread::spawn(move || {
        runtime.block_on(async {
            tokio::select! {
                _ = interrupt.recv() => {}
                _ = terminate.recv() => {}
            }
        });
        REQUESTED.store(true, Ordering::Relaxed);
    });
    Ok(())
}

#[cfg(not(unix))]
fn listen(runtime: Runtime) -> io::Result<()> {
    std::thread::spawn(move || {
        if runtime.block_on(tokio::signal::ctrl_c()).is_ok() {
            REQUESTED.store(true, Ordering::Relaxed);
        }
    });
    Ok(())
}
