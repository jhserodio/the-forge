//! Voice control: from sound to a command, without a language model.
use crate::config::{Config, Voice};
use anyhow::{Context, Result, ensure};
use std::{
    collections::VecDeque,
    env,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command as Process, Stdio},
    sync::mpsc::{TrySendError, sync_channel},
    thread,
};

const WAKE: &str = "forgeonfire";
/// How many letters of the wake phrase may be misheard.
const TOLERANCE: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Status,
    /// `None` means the default model.
    Start(Option<String>),
    Stop,
    Sleep,
    Wake,
    History,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// Not meant for The Forge.
    Other,
    /// Only the wake phrase: the command comes next.
    Called,
    /// Meant for The Forge, but not a command it knows.
    Unknown,
    Command(Command),
}

/// Lower case, without accents or punctuation.
fn words(text: &str) -> Vec<String> {
    let plain = |c: char| match c {
        'á' | 'à' | 'â' | 'ã' => 'a',
        'é' | 'ê' => 'e',
        'í' => 'i',
        'ó' | 'ô' | 'õ' => 'o',
        'ú' | 'ü' => 'u',
        'ç' => 'c',
        c if c.is_alphanumeric() => c,
        _ => ' ',
    };
    let text: String = text.to_lowercase().chars().map(plain).collect();
    text.split_whitespace().map(str::to_owned).collect()
}

/// How many letters have to change to turn one word into the other.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let change = diagonal + usize::from(x != *y);
            diagonal = row[j + 1];
            row[j + 1] = change.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[b.len()]
}

/// What follows the wake phrase, wherever it is in the sentence.
fn after_wake(words: &[String]) -> Option<&[String]> {
    let mut best = None;
    for start in 0..words.len() {
        for end in start + 1..=words.len().min(start + 4) {
            let far = distance(&words[start..end].concat(), WAKE);
            if far <= TOLERANCE && best.is_none_or(|(d, _)| far < d) {
                best = Some((far, end));
            }
        }
    }
    best.map(|(_, end)| &words[end..])
}

/// The action a word asks for, in Portuguese or English.
fn verb(word: &str) -> Option<Command> {
    Some(match word {
        "status" | "estado" | "situacao" => Command::Status,
        "historico" | "history" => Command::History,
        "para" | "pare" | "parar" | "stop" | "desliga" | "desligue" | "desligar" | "derruba"
        | "derrube" | "derrubar" | "encerra" | "encerre" | "encerrar" => Command::Stop,
        "dorme" | "durma" | "dormir" | "sleep" | "suspende" | "suspenda" | "suspender"
        | "pausa" | "pause" | "pausar" => Command::Sleep,
        "acorda" | "acorde" | "acordar" | "wake" | "resume" => Command::Wake,
        "inicia" | "inicie" | "iniciar" | "start" | "sobe" | "suba" | "subir" | "liga"
        | "ligue" | "ligar" | "levanta" | "levante" | "levantar" | "carrega" | "carregue"
        | "carregar" | "load" | "roda" | "rode" | "rodar" | "run" | "usa" | "use" | "usar"
        | "troca" | "troque" | "trocar" | "muda" | "mude" | "mudar" | "switch" => {
            Command::Start(None)
        }
        _ => return None,
    })
}
/// Words that change nothing. A negation is not here, so "do not stop" does nothing.
fn filler(word: &str) -> bool {
    const FILLER: [&str; 32] = [
        "please", "por", "favor", "the", "o", "a", "is", "what", "s", "qual", "como", "esta",
        "show", "me", "mostra", "mostre", "model", "modelo", "atual", "agora", "now", "go", "up",
        "to", "para", "pro", "pra", "number", "numero", "com", "with", "do",
    ];
    FILLER.contains(&word)
}
/// "quatro", "four", "04" and "4" are the same name.
fn squash<'a>(words: impl Iterator<Item = &'a str>) -> String {
    let digits = words.map(|w| match w {
        "zero" => "0",
        "um" | "uma" | "one" => "1",
        "dois" | "duas" | "two" => "2",
        "tres" | "three" => "3",
        "quatro" | "four" => "4",
        "cinco" | "five" => "5",
        "seis" | "six" => "6",
        "sete" | "seven" => "7",
        "oito" | "eight" => "8",
        "nove" | "nine" => "9",
        w => w,
    });
    digits.collect::<String>().trim_start_matches('0').into()
}

/// Understand one sentence. After `Called`, the next one needs no wake phrase.
pub fn understand(text: &str, called: bool, cfg: &Config) -> Heard {
    let all = words(text);
    let rest = match after_wake(&all) {
        Some([]) => return Heard::Called,
        Some(rest) => rest,
        None if called && !all.is_empty() => &all,
        None => return Heard::Other,
    };
    let mut rest = rest.iter().map(String::as_str);
    let command = loop {
        // Verbs first: "para" is both "stop" and "to".
        match rest.next() {
            Some(word) => match verb(word) {
                Some(command) => break command,
                None if filler(word) => {}
                None => return Heard::Unknown,
            },
            None => return Heard::Unknown,
        }
    };
    let object = squash(rest.filter(|w| !filler(w)));
    Heard::Command(match command {
        Command::Status | Command::History => command,
        Command::Start(_) if !object.is_empty() => {
            let named = |name: &str| squash(words(name).iter().map(String::as_str));
            let same = |name: &str| {
                let name = named(name);
                name == object || object.len() >= 3 && distance(&name, &object) <= 1
            };
            match cfg.models.iter().find(|(id, m)| same(id) || same(&m.alias)) {
                Some((id, _)) => Command::Start(Some(id.clone())),
                None => return Heard::Unknown,
            }
        }
        // "stop" and something else may be half of another sentence.
        _ if !object.is_empty() => return Heard::Unknown,
        command => command,
    })
}

const RATE: usize = 16_000;
/// 30 ms.
const FRAME: usize = RATE * 3 / 100;
const BEFORE: usize = 10;
const TO_BEGIN: usize = 3;
const TO_END: usize = 25;
const SHORTEST: usize = 10;
/// Commands are short; anything longer is a conversation, music or television.
const LONGEST: usize = 330;

/// Cuts a stream of sound into utterances by loudness.
pub struct Segmenter {
    /// Loudness of the room, followed slowly.
    room: f32,
    before: VecDeque<Vec<i16>>,
    current: Vec<i16>,
    /// Loud frames in this utterance, and quiet ones since the last loud one.
    loud: usize,
    quiet: usize,
}
impl Default for Segmenter {
    fn default() -> Self {
        Self {
            room: 100.0,
            before: VecDeque::new(),
            current: vec![],
            loud: 0,
            quiet: 0,
        }
    }
}
impl Segmenter {
    /// Take one frame; an utterance comes back when the speaker pauses.
    pub fn push(&mut self, frame: &[i16]) -> Option<Vec<i16>> {
        let sum: f32 = frame.iter().map(|s| f32::from(*s).powi(2)).sum();
        let level = (sum / frame.len().max(1) as f32).sqrt();
        let loud = level > (self.room * 3.0).max(100.0);
        if self.current.is_empty() {
            self.before.push_back(frame.to_vec());
            if self.before.len() > BEFORE {
                self.before.pop_front();
            }
            if loud {
                self.loud += 1;
            } else {
                self.loud = 0;
                self.room += (level - self.room) * 0.05;
            }
            if self.loud >= TO_BEGIN {
                self.current = self.before.drain(..).flatten().collect();
            }
            return None;
        }
        // Past the limit only the end matters, and a constant noise becomes the room.
        let long = self.current.len() >= LONGEST * FRAME;
        if long {
            self.room += (level - self.room) * 0.02;
        } else {
            self.current.extend(frame);
        }
        if loud {
            self.loud += 1;
            self.quiet = 0;
        } else {
            self.quiet += 1;
        }
        if self.quiet < TO_END {
            return None;
        }
        self.finish()
    }
    /// End the current utterance now.
    pub fn finish(&mut self) -> Option<Vec<i16>> {
        let sound = std::mem::take(&mut self.current);
        let spoken = std::mem::take(&mut self.loud);
        self.quiet = 0;
        (spoken >= SHORTEST && sound.len() < LONGEST * FRAME).then_some(sound)
    }
}

/// A 16 kHz mono WAV file.
fn wav(samples: &[i16]) -> Vec<u8> {
    let size = samples.len() as u32 * 2;
    let rate = RATE as u32;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend(b"\x02\0\x10\0data");
    out.extend(size.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

/// Speech must not reach a disk, so only memory-backed directories are used.
fn memory() -> Result<PathBuf> {
    env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .into_iter()
        .chain([PathBuf::from("/dev/shm")])
        .find(|p| p.is_dir())
        .context("XDG_RUNTIME_DIR and /dev/shm are both missing")
}

fn process(command: &[String]) -> Result<Process> {
    let (program, args) = command.split_first().context("empty command")?;
    let program = crate::paths::program(Path::new(program))
        .with_context(|| format!("{program} is not an executable program"))?;
    let mut process = Process::new(program);
    process.args(args).stdin(Stdio::null());
    Ok(process)
}

fn transcribe(voice: &Voice, samples: &[i16]) -> Result<String> {
    // Deleted when it goes out of scope, also after an error.
    let mut file = tempfile::Builder::new()
        .prefix("the-forge-")
        .suffix(".wav")
        .tempfile_in(memory()?)?;
    file.write_all(&wav(samples))?;
    let path = file.path().to_str().context("temporary path")?;
    let command: Vec<_> = voice
        .transcriber
        .iter()
        .map(|a| a.replace("{audio}", path))
        .collect();
    let out = process(&command)?.output()?;
    ensure!(
        out.status.success(),
        "the transcriber failed: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&out.stdout).trim().into())
}

struct Recorder(Child);
impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Pass every sentence heard to `obey` until the recorder ends. When `obey` returns
/// true it did something, and what was said meanwhile is ignored.
pub fn listen(voice: &Voice, mut obey: impl FnMut(&str) -> bool) -> Result<()> {
    let mut recorder = Recorder(
        process(&voice.recorder)?
            .stdout(Stdio::piped())
            .spawn()
            .context("recorder")?,
    );
    let mut sound = recorder.0.stdout.take().context("recorder output")?;
    let (send, utterances) = sync_channel::<Vec<i16>>(4);
    let reader = thread::spawn(move || {
        let mut segmenter = Segmenter::default();
        let mut bytes = [0; FRAME * 2];
        while sound.read_exact(&mut bytes).is_ok() {
            let samples = bytes.as_chunks::<2>().0.iter();
            let frame: Vec<_> = samples.map(|b| i16::from_le_bytes(*b)).collect();
            if let Some(utterance) = segmenter.push(&frame) {
                // Full means the transcriber is behind; old speech is of no use.
                if let Err(TrySendError::Disconnected(_)) = send.try_send(utterance) {
                    return;
                }
            }
        }
        if let Some(utterance) = segmenter.finish() {
            let _ = send.send(utterance);
        }
    });
    while let Ok(utterance) = utterances.recv() {
        if obey(&transcribe(voice, &utterance)?) {
            while utterances.try_recv().is_ok() {}
        }
    }
    let _ = reader.join();
    let status = recorder.0.wait()?;
    ensure!(status.success(), "the recorder stopped: {status}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hear(text: &str) -> Heard {
        understand(
            text,
            false,
            &Config::parse(crate::config::TEMPLATE).unwrap(),
        )
    }

    #[test]
    fn commands_are_understood_in_both_languages() {
        let start = |id: &str| Command::Start(Some(id.into()));
        for (text, command) in [
            ("Forge on Fire, status.", Command::Status),
            ("Forge on Fire, qual o status do modelo?", Command::Status),
            ("Forge on Fire, para o modelo.", Command::Stop),
            ("Forge on Fire, stop the model", Command::Stop),
            ("Forge on Fire, por favor, desliga", Command::Stop),
            ("Forge on Fire. Go to sleep!", Command::Sleep),
            ("Forge on Fire, acorda", Command::Wake),
            ("Forge on Fire, wake up", Command::Wake),
            ("Forge on Fire, mostra o histórico", Command::History),
            ("Forge on Fire, start", Command::Start(None)),
            ("Forge on Fire, start coder", start("coder")),
            ("Forge on Fire, troca para o master", start("master")),
            (
                "Forge on Fire, switch to the Master model.",
                start("master"),
            ),
        ] {
            assert_eq!(hear(text), Heard::Command(command), "{text}");
        }
    }

    #[test]
    fn a_number_is_also_a_name() {
        let text = crate::config::TEMPLATE.replace("models.master", "models.05");
        let cfg = Config::parse(&text).unwrap();
        for said in [
            "start model 5",
            "troca para o modelo cinco",
            "use zero five",
        ] {
            assert_eq!(
                understand(&format!("Forge on Fire, {said}"), false, &cfg),
                Heard::Command(Command::Start(Some("05".into()))),
                "{said}"
            );
        }
    }

    #[test]
    fn the_wake_phrase_may_be_misheard_but_not_missing() {
        // Real transcripts of the phrase.
        for text in [
            "Forge on Fidi, status",
            "Forgas on Fire. Status",
            "Ok, forge um fire status",
        ] {
            assert_eq!(hear(text), Heard::Command(Command::Status), "{text}");
        }
        for text in [
            "",
            ".",
            "status",
            "Could you stop the music and start the movie?",
            "Amanhã eu vou parar no mercado e comprar pão.",
            "The forest is on fire, stop",
        ] {
            assert_eq!(hear(text), Heard::Other, "{text}");
        }
    }

    #[test]
    fn doubt_does_nothing() {
        for text in [
            "Forge on Fire, do not stop",
            "Forge on Fire, não para o modelo",
            "Forge on Fire, para o modelo quatro",
            "Forge on Fire, start model nine",
            "Forge on Fire, make me a sandwich",
        ] {
            assert_eq!(hear(text), Heard::Unknown, "{text}");
        }
    }

    #[test]
    fn a_pause_after_the_wake_phrase_is_fine() {
        let cfg = Config::parse(crate::config::TEMPLATE).unwrap();
        assert_eq!(hear("Forge on Fire."), Heard::Called);
        let stop = Heard::Command(Command::Stop);
        assert_eq!(understand("Para o modelo.", true, &cfg), stop);
        assert_eq!(understand("...", true, &cfg), Heard::Other);
    }

    /// `level` for some seconds, as a tone.
    fn tone(level: f32, seconds: f32) -> Vec<i16> {
        (0..(RATE as f32 * seconds) as usize)
            .map(|i| ((i as f32 * 0.3).sin() * level) as i16)
            .collect()
    }
    fn cut(parts: &[Vec<i16>]) -> Vec<f32> {
        let mut s = Segmenter::default();
        let seconds = |u: Vec<i16>| u.len() as f32 / RATE as f32;
        let mut found: Vec<_> = parts
            .concat()
            .as_chunks::<FRAME>()
            .0
            .iter()
            .filter_map(|f| s.push(f))
            .map(seconds)
            .collect();
        found.extend(s.finish().map(seconds));
        found
    }

    #[test]
    fn speech_is_cut_at_the_pauses() {
        let quiet = || tone(40.0, 1.5);
        let found = cut(&[
            quiet(),
            tone(3000.0, 1.0),
            quiet(),
            tone(2000.0, 2.0),
            quiet(),
        ]);
        assert_eq!(found.len(), 2, "{found:?}");
        // With a little of what came before and after.
        assert!(
            (1.5..2.2).contains(&found[0]) && (2.5..3.2).contains(&found[1]),
            "{found:?}"
        );
        assert!(
            cut(&[quiet(), tone(9000.0, 0.1), quiet()]).is_empty(),
            "a click"
        );
    }

    #[test]
    fn a_noisy_room_is_learned() {
        let fan = || tone(900.0, 25.0);
        assert!(cut(&[tone(40.0, 1.0), fan()]).is_empty());
        let found = cut(&[tone(40.0, 1.0), fan(), tone(9000.0, 1.0), tone(900.0, 1.5)]);
        assert_eq!(found.len(), 1, "{found:?}");
    }
}
