//! Path of Building without a window: runs in its own process (this same program with --engine) and answers one JSON line for each order.
use crate::T;
use crate::data::{self, Json};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

pub const NO_WINDOW: u32 = 0x0800_0000;
const LIMIT: Duration = Duration::from_secs(90);

struct Running {
    child: Child,
    orders: ChildStdin,
    answers: Receiver<String>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
pub struct Engine {
    running: Mutex<Option<Running>>,
    /// Who hosts it, if it is not this same program.
    program: Option<PathBuf>,
}

impl Engine {
    /// For the tests, which are another program.
    pub fn hosted_by(program: PathBuf) -> Self {
        Engine { program: Some(program), ..Default::default() }
    }

    fn start(&self) -> Result<Running, String> {
        let log = std::fs::File::create(data::path("datos/motor.log")).map_err(|e| e.to_string())?;
        let exe = self.program.clone().map_or_else(std::env::current_exe, Ok).map_err(|e| e.to_string())?;
        let mut child = Command::new(exe)
            .arg("--engine")
            .env("POE2_ASSISTANT", data::root())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(log)
            .creation_flags(NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
        let (orders, out) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let (tx, answers) = channel();
        std::thread::spawn(move || {
            let mut out = BufReader::new(out);
            let mut line = vec![];
            while let Ok(1..) = out.read_until(b'\n', &mut line) {
                if let Some(t) = line.strip_prefix(b"@@") {
                    if tx.send(String::from_utf8_lossy(t).trim().to_string()).is_err() {
                        break;
                    }
                }
                line.clear();
            }
        });
        let r = Running { child, orders, answers };
        match r.answers.recv_timeout(LIMIT) {
            Ok(t) if t == "LISTO" => Ok(r),
            _ => Err(T!("El motor se cerró. Mira datos/motor.log")),
        }
    }

    /// `d`: the data of the order, as a JSON object.
    pub fn ask(&self, order: &str, mut d: Json) -> Result<Json, String> {
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        if running.as_mut().is_none_or(|r| r.child.try_wait().ok().flatten().is_some()) {
            *running = None;
            *running = Some(self.start()?);
        }
        d["orden"] = order.into();
        let r = running.as_mut().unwrap();
        let answer = match writeln!(r.orders, "{}", ascii(&d.to_string())).and_then(|_| r.orders.flush()) {
            Ok(()) => r.answers.recv_timeout(LIMIT),
            Err(_) => Err(RecvTimeoutError::Disconnected),
        };
        match answer {
            Ok(t) => serde_json::from_str(&t).map_err(|e| e.to_string()),
            Err(_) => {
                *running = None; // it broke or got stuck: the next order starts another one
                Err(T!("El motor se cerró. Mira datos/motor.log"))
            }
        }
    }

    /// Nobody is asking it anything: see `win::rest`.
    pub fn rest(&self) {
        if let Ok(r) = self.running.try_lock() {
            if let Some(r) = r.as_ref() {
                crate::win::rest(Some(&r.child));
            }
        }
    }

    pub fn stop(&self) {
        if let Ok(mut r) = self.running.try_lock() {
            *r = None;
        }
    }
}

/// JSON with everything outside ASCII written as \uXXXX, whatever the code page of the console is.
fn ascii(t: &str) -> String {
    let mut r = String::with_capacity(t.len());
    for c in t.chars() {
        if c.is_ascii() {
            r.push(c);
        } else {
            for u in c.encode_utf16(&mut [0; 2]) {
                r.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    r
}

/// The other side: this process becomes the engine.
pub fn host() -> ! {
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW, SetDllDirectoryW};
    use windows::core::s;
    type State = *mut std::ffi::c_void;
    let pob = data::path("pob");
    let fail = |t: String| -> ! {
        eprintln!("MOTOR: {t}");
        std::process::exit(1)
    };
    if let Err(e) = std::env::set_current_dir(&pob) {
        fail(e.to_string());
    }
    let code = unsafe {
        let _ = SetDllDirectoryW(crate::win::pcwstr(&crate::win::wide(&pob.to_string_lossy())));
        let lua = LoadLibraryW(crate::win::pcwstr(&crate::win::wide(&pob.join("lua51.dll").to_string_lossy()))).unwrap_or_else(|e| fail(e.message()));
        macro_rules! f {
            ($name:expr, $t:ty) => {
                std::mem::transmute::<_, $t>(GetProcAddress(lua, s!($name)).unwrap_or_else(|| fail(format!("sin {}", $name))))
            };
        }
        let new_state = f!("luaL_newstate", unsafe extern "C" fn() -> State);
        let open_libs = f!("luaL_openlibs", unsafe extern "C" fn(State));
        let load_file = f!("luaL_loadfile", unsafe extern "C" fn(State, *const std::ffi::c_char) -> i32);
        let call = f!("lua_pcall", unsafe extern "C" fn(State, i32, i32, i32) -> i32);
        let to_text = f!("lua_tolstring", unsafe extern "C" fn(State, i32, *mut usize) -> *const std::ffi::c_char);
        let l = new_state();
        open_libs(l);
        if load_file(l, c"../motor/motor.lua".as_ptr()) != 0 || call(l, 0, 0, 0) != 0 {
            let t = to_text(l, -1, std::ptr::null_mut());
            fail(if t.is_null() { "error desconocido".into() } else { std::ffi::CStr::from_ptr(t).to_string_lossy().into_owned() });
        }
        0
    };
    std::process::exit(code)
}
