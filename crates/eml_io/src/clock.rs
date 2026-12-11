//! runのタイマーが使う時計の選び方 (docs/spec/io.mdの「時計とdriver」)。

/// タイマーが使う時計の選び方。`eml_io::Clock::real`と`eml_io::Clock::virtual_time`でだけ作る。
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    virtual_time: bool,
}

impl Clock {
    /// 単調な本物の時計で眠る本物のdriver。
    pub fn real() -> Clock {
        Clock {
            virtual_time: false,
        }
    }

    /// すべてのタスクが待つときにだけ進むテストのdriver。
    pub fn virtual_time() -> Clock {
        Clock { virtual_time: true }
    }

    /// 仮想の時計か。
    pub fn is_virtual(self) -> bool {
        self.virtual_time
    }
}
