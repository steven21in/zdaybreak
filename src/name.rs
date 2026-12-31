//! What Zarus OS's browser is called wherever people see it. The desktop reads this same
//! file (src/winapp.rs). The program's file stays browser.exe, and websites are told
//! what they were told before (apps/engine/engine.c).

pub const NAME: &str = "Daybreak";
