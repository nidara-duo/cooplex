//! Игра вдвоём по интернету. Соединение прямое и зашифрованное (iroh); если роутеры не дают
//! соединиться напрямую, трафик идёт через публичный ретранслятор iroh. Свой сервер не нужен.
//!
//! Главный — мамин компьютер: он считает игру и никогда никого не ждёт, поэтому у мамы ничего
//! не подтормаживает, даже если у гостя плохой интернет. Гость получает снимок мира, а дальше
//! только нажатия обоих и повторяет ту же игру у себя.

use bevy::prelude::*;
use iroh::endpoint::{presets, Connection, RecvStream, SendStream};
use iroh::{Endpoint, EndpointId, SecretKey};
use cooplex_core::Input;
use std::sync::{mpsc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc as tmpsc;

const ALPN: &[u8] = b"cooplex-na-dvoih/2";
const MAX_FRAME: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    /// Хозяин → гость: уровень целиком (тема оформления, название, мир).
    World { theme: u8, name: String, bytes: Vec<u8> },
    /// Хозяин → гость: нажатия обоих за один тик и, иногда, контрольная сумма.
    Tick { a: Input, b: Input, sum: u32 },
    /// Хозяин → гость: мама сейчас в меню.
    Lobby,
    /// Хозяин → гость: пауза.
    Pause(bool),
    /// Гость → хозяин: мои нажатия за тик.
    Keys(Input),
    /// Гость → хозяин: картина разошлась, пришли снимок заново.
    Resync,
    /// В обе стороны: «смотри сюда».
    Ping { x: u8, y: u8 },
}

impl Msg {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Msg::World { theme, name, bytes } => {
                let mut o = vec![1, *theme, name.len().min(255) as u8];
                o.extend(&name.as_bytes()[..name.len().min(255)]);
                o.extend(bytes);
                o
            }
            Msg::Tick { a, b, sum } => {
                let mut o = vec![2];
                o.extend(a.0.to_le_bytes());
                o.extend(b.0.to_le_bytes());
                o.extend(sum.to_le_bytes());
                o
            }
            Msg::Lobby => vec![3],
            Msg::Pause(p) => vec![4, *p as u8],
            Msg::Keys(i) => {
                let mut o = vec![5];
                o.extend(i.0.to_le_bytes());
                o
            }
            Msg::Resync => vec![6],
            Msg::Ping { x, y } => vec![7, *x, *y],
        }
    }

    pub fn decode(b: &[u8]) -> Option<Msg> {
        let two = |i: usize| Some(Input(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?])));
        Some(match *b.first()? {
            1 => {
                let n = *b.get(2)? as usize;
                Msg::World {
                    theme: b[1],
                    name: String::from_utf8_lossy(b.get(3..3 + n)?).into_owned(),
                    bytes: b.get(3 + n..)?.to_vec(),
                }
            }
            2 => Msg::Tick { a: two(1)?, b: two(3)?, sum: u32::from_le_bytes(b.get(5..9)?.try_into().ok()?) },
            3 => Msg::Lobby,
            4 => Msg::Pause(*b.get(1)? != 0),
            5 => Msg::Keys(two(1)?),
            6 => Msg::Resync,
            7 => Msg::Ping { x: *b.get(1)?, y: *b.get(2)? },
            _ => return None,
        })
    }
}

enum Cmd {
    Host,
    Join(String),
    Stop,
    Send(Vec<u8>),
}

pub enum NetEvent {
    /// Дверь открыта, гостя можно звать по этому коду.
    DoorOpen,
    Connected,
    Message(Msg),
    Lost(String),
    Failed(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Off,
    Host,
    Guest,
}

#[derive(Resource)]
pub struct Net {
    cmd: tmpsc::UnboundedSender<Cmd>,
    thread: Option<std::thread::JoinHandle<()>>,
    events: Mutex<mpsc::Receiver<NetEvent>>,
    pub role: Role,
    pub connected: bool,
    /// Человеческая строка о том, что происходит.
    pub status: String,
    pub code: String,
}

/// Постоянный ключ этого компьютера; создаётся один раз.
pub fn new_key() -> [u8; 32] {
    SecretKey::generate().to_bytes()
}

pub fn code_of(key: &[u8; 32]) -> String {
    SecretKey::from_bytes(key).public().to_z32()
}

/// Код могли скопировать вместе с пробелами или кавычками из мессенджера.
pub fn clean_code(s: &str) -> Option<String> {
    let c: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    EndpointId::from_z32(&c).ok().map(|_| c)
}

impl Net {
    pub fn new(key: [u8; 32]) -> Net {
        let (cmd, cmd_rx) = tmpsc::unbounded_channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build();
            match rt {
                Ok(rt) => rt.block_on(serve(key, cmd_rx, ev_tx)),
                Err(e) => {
                    let _ = ev_tx.send(NetEvent::Failed(format!("сеть не запустилась: {e}")));
                }
            }
        });
        Net {
            cmd,
            thread: Some(thread),
            events: Mutex::new(ev_rx),
            role: Role::Off,
            connected: false,
            status: String::new(),
            code: code_of(&key),
        }
    }

    pub fn host(&mut self) {
        self.role = Role::Host;
        self.connected = false;
        self.status = "Открываю дверь…".into();
        let _ = self.cmd.send(Cmd::Host);
    }
    pub fn join(&mut self, code: &str) {
        self.role = Role::Guest;
        self.connected = false;
        self.status = "Стучусь в дверь…".into();
        let _ = self.cmd.send(Cmd::Join(code.to_string()));
    }
    pub fn stop(&mut self) {
        self.role = Role::Off;
        self.connected = false;
        self.status.clear();
        let _ = self.cmd.send(Cmd::Stop);
    }
    /// Игру закрывают: прощаемся, чтобы второй игрок узнал об этом сразу, а не через полминуты.
    pub fn close(&mut self) {
        self.cmd = tmpsc::unbounded_channel().0;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
    pub fn send(&self, m: &Msg) {
        if self.connected {
            let _ = self.cmd.send(Cmd::Send(m.encode()));
        }
    }
    pub fn poll(&self) -> Vec<NetEvent> {
        self.events.lock().map(|r| r.try_iter().collect()).unwrap_or_default()
    }
}

async fn serve(key: [u8; 32], mut cmd: tmpsc::UnboundedReceiver<Cmd>, ev: mpsc::Sender<NetEvent>) {
    let mut task: Option<tokio::task::JoinHandle<()>> = None;
    let mut out: Option<tmpsc::UnboundedSender<Vec<u8>>> = None;
    while let Some(c) = cmd.recv().await {
        if let Cmd::Send(b) = c {
            if let Some(o) = &out {
                let _ = o.send(b);
            }
            continue;
        }
        farewell(&mut task, &mut out).await;
        let (tx, rx) = tmpsc::unbounded_channel();
        let ev = ev.clone();
        task = match c {
            Cmd::Host => Some(tokio::spawn(async move {
                if let Err(e) = host(key, rx, &ev).await {
                    let _ = ev.send(NetEvent::Failed(e));
                }
            })),
            Cmd::Join(code) => Some(tokio::spawn(async move {
                if let Err(e) = join(&code, rx, &ev).await {
                    let _ = ev.send(NetEvent::Failed(e));
                }
            })),
            _ => None,
        };
        out = task.is_some().then_some(tx);
    }
    farewell(&mut task, &mut out).await;
}

/// Закрываем канал и даём прежнему соединению попрощаться.
async fn farewell(task: &mut Option<tokio::task::JoinHandle<()>>, out: &mut Option<tmpsc::UnboundedSender<Vec<u8>>>) {
    drop(out.take());
    if let Some(t) = task.take() {
        let abort = t.abort_handle();
        if tokio::time::timeout(Duration::from_secs(2), t).await.is_err() {
            abort.abort();
        }
    }
}

type Out = tmpsc::UnboundedReceiver<Vec<u8>>;

async fn host(key: [u8; 32], mut out: Out, ev: &mpsc::Sender<NetEvent>) -> Result<(), String> {
    let ep = Endpoint::builder(presets::N0)
        .secret_key(SecretKey::from_bytes(&key))
        .alpns(vec![ALPN.to_vec()])
        .bind()
        .await
        .map_err(|e| format!("не получилось открыть дверь: {e}"))?;
    if tokio::time::timeout(Duration::from_secs(15), ep.online()).await.is_err() {
        ep.close().await;
        return Err("нет связи с интернетом".into());
    }
    let _ = ev.send(NetEvent::DoorOpen);
    loop {
        let incoming = tokio::select! {
            i = ep.accept() => i,
            m = out.recv() => {
                // Пока гостя нет, слать некому; закрытый канал — просьба остановиться.
                if m.is_none() { break }
                continue;
            }
        };
        let Some(incoming) = incoming else { break };
        let Ok(conn) = incoming.await else { continue };
        // Гость открывает поток и сразу здоровается, иначе мы бы его не увидели.
        let hello = tokio::time::timeout(Duration::from_secs(10), conn.accept_bi()).await;
        let Ok(Ok((tx, rx))) = hello else { continue };
        while out.try_recv().is_ok() {}
        let _ = ev.send(NetEvent::Connected);
        let alive = talk(&conn, tx, rx, &mut out, ev).await;
        conn.close(0u32.into(), b"bye");
        if !alive {
            break;
        }
        let _ = ev.send(NetEvent::Lost("Гость ушёл. Дверь открыта".into()));
    }
    ep.close().await;
    Ok(())
}

async fn join(code: &str, mut out: Out, ev: &mpsc::Sender<NetEvent>) -> Result<(), String> {
    let id = EndpointId::from_z32(code).map_err(|_| "это не похоже на код".to_string())?;
    let ep = Endpoint::bind(presets::N0).await.map_err(|e| format!("сеть не запустилась: {e}"))?;
    // Дверь могут открыть чуть позже, чем мы постучались, поэтому стучим, пока не откроют.
    let knock = async {
        loop {
            if let Ok(Ok(c)) = tokio::time::timeout(Duration::from_secs(12), ep.connect(id, ALPN)).await {
                break c;
            }
            tokio::time::sleep(Duration::from_millis(1500)).await;
        }
    };
    let conn = tokio::select! {
        c = tokio::time::timeout(Duration::from_secs(60), knock) => c,
        _ = async { while out.recv().await.is_some() {} } => {
            ep.close().await;
            return Ok(());
        }
    };
    let conn = match conn {
        Ok(c) => c,
        Err(_) => {
            ep.close().await;
            return Err("Никто не открывает. Проверьте, что у хозяина запущена игра и открыта дверь гостю".into());
        }
    };
    let (mut tx, rx) = conn.open_bi().await.map_err(|e| e.to_string())?;
    write(&mut tx, &Msg::Resync.encode()).await.map_err(|_| "связь оборвалась".to_string())?;
    let _ = ev.send(NetEvent::Connected);
    let alive = talk(&conn, tx, rx, &mut out, ev).await;
    conn.close(0u32.into(), b"bye");
    ep.close().await;
    if alive {
        let _ = ev.send(NetEvent::Lost("Хозяин закрыл дверь или пропала связь".into()));
    }
    Ok(())
}

async fn write(tx: &mut SendStream, b: &[u8]) -> Result<(), ()> {
    let mut f = Vec::with_capacity(b.len() + 4);
    f.extend((b.len() as u32).to_le_bytes());
    f.extend(b);
    tx.write_all(&f).await.map_err(|_| ())
}

async fn read(rx: &mut RecvStream) -> Option<Vec<u8>> {
    let mut n = [0u8; 4];
    rx.read_exact(&mut n).await.ok()?;
    let n = u32::from_le_bytes(n) as usize;
    if n > MAX_FRAME {
        return None;
    }
    let mut b = vec![0; n];
    rx.read_exact(&mut b).await.ok()?;
    Some(b)
}

/// Обмен сообщениями до разрыва. Возвращает false, если нас попросили остановиться.
async fn talk(
    conn: &Connection,
    mut tx: SendStream,
    mut rx: RecvStream,
    out: &mut Out,
    ev: &mpsc::Sender<NetEvent>,
) -> bool {
    let inbox = ev.clone();
    let mut reader = tokio::spawn(async move {
        while let Some(b) = read(&mut rx).await {
            if let Some(m) = Msg::decode(&b) {
                if inbox.send(NetEvent::Message(m)).is_err() {
                    break;
                }
            }
        }
    });
    let alive = loop {
        tokio::select! {
            m = out.recv() => match m {
                Some(b) => if write(&mut tx, &b).await.is_err() { break true },
                None => break false,
            },
            _ = &mut reader => break true,
            _ = conn.closed() => break true,
        }
    };
    reader.abort();
    alive
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_survive_the_wire_and_garbage_is_ignored() {
        let all = [
            Msg::World { theme: 3, name: "Ёлка".into(), bytes: vec![1, 2, 3] },
            Msg::Tick { a: Input(5), b: Input(0x7ff), sum: 77 },
            Msg::Lobby,
            Msg::Pause(true),
            Msg::Keys(Input(9)),
            Msg::Resync,
            Msg::Ping { x: 4, y: 9 },
        ];
        for m in all {
            let b = m.encode();
            assert_eq!(Msg::decode(&b), Some(m));
            for cut in 0..b.len().min(8) {
                let _ = Msg::decode(&b[..cut]);
            }
        }
        assert_eq!(Msg::decode(&[99, 1]), None);
    }

    #[test]
    fn code_is_stable_and_forgiving() {
        let key = new_key();
        let code = code_of(&key);
        assert_eq!(code, code_of(&key));
        assert_eq!(clean_code(&format!("  «{}»\n", code.to_uppercase())), Some(code));
        assert_eq!(clean_code("привет"), None);
    }

    /// Настоящее соединение двух сторон по коду. Нужен интернет, поэтому запускается отдельно:
    /// `cargo test -p cooplex -- --ignored`
    #[test]
    #[ignore]
    fn two_players_meet_over_the_internet() {
        let mut mum = Net::new(new_key());
        let mut son = Net::new(new_key());
        let wait = |n: &Net, secs: u64, want: &dyn Fn(&NetEvent) -> bool| {
            let end = std::time::Instant::now() + Duration::from_secs(secs);
            while std::time::Instant::now() < end {
                for e in n.poll() {
                    if let NetEvent::Failed(e) = &e {
                        panic!("{e}");
                    }
                    if want(&e) {
                        return;
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("не дождались");
        };
        mum.host();
        wait(&mum, 20, &|e| matches!(e, NetEvent::DoorOpen));
        let code = mum.code.clone();
        son.join(&code);
        wait(&son, 30, &|e| matches!(e, NetEvent::Connected));
        wait(&mum, 10, &|e| matches!(e, NetEvent::Connected));
        (mum.connected, son.connected) = (true, true);
        let world = Msg::World { theme: 1, name: "т".into(), bytes: vec![7; 9000] };
        mum.send(&world);
        wait(&son, 10, &|e| matches!(e, NetEvent::Message(m) if *m == world));
        let t = std::time::Instant::now();
        son.send(&Msg::Keys(Input(3)));
        wait(&mum, 10, &|e| matches!(e, NetEvent::Message(Msg::Keys(Input(3)))));
        println!("нажатие долетело за {:?}", t.elapsed());
        // Гость ушёл и вернулся — дверь всё ещё открыта.
        son.stop();
        wait(&mum, 15, &|e| matches!(e, NetEvent::Lost(_)));
        son.join(&code);
        wait(&son, 30, &|e| matches!(e, NetEvent::Connected));
    }
}
