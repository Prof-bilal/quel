use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::PathBuf};

pub const COLORS: [[u8; 3]; 8] = [
    [255, 189, 78],
    [155, 218, 210],
    [189, 173, 245],
    [255, 159, 139],
    [245, 185, 213],
    [161, 211, 253],
    [203, 232, 130],
    [240, 235, 222],
];
// Saved model indices are append-only. The first four retain their provider families.
pub const MODELS: [&str; 16] = [
    "Llama 3.2",
    "Claude Sonnet",
    "GPT-4o",
    "Gemini Pro",
    "Qwen 3",
    "Gemma 3",
    "DeepSeek R1",
    "Claude Haiku",
    "Claude Opus",
    "Claude Sonnet 4",
    "GPT-4o mini",
    "GPT-4.1",
    "o3",
    "Gemini Flash",
    "Gemini Flash Lite",
    "Gemini 2.5 Pro",
];
pub const PROVIDERS: [&str; 4] = ["Ollama", "Anthropic", "OpenAI", "Google"];
pub const MODEL_PROVIDER: [usize; MODELS.len()] = [0, 1, 2, 3, 0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3];

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effort {
    Low,
    #[default]
    Medium,
    High,
}
pub const SKILLS: [&str; 5] = ["None", "Planning", "Research", "Code review", "Writing"];
pub const SHAPES: [&str; 4] = ["Ghost", "Round", "Tall", "Squishy"];
pub const HATS: [&str; 4] = ["None", "Headset", "Helmet", "Beanie"];
pub const EYES: [&str; 3] = ["None", "Glasses", "Binoculars"];
pub const PROPS: [&str; 3] = ["None", "Wrench", "Clipboard"];
pub const MOODS: [&str; 3] = ["Happy", "Curious", "Sleepy"];
#[derive(Clone, Copy, Serialize, Deserialize, Default, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    pub shape: usize,
    pub color: [u8; 3],
    pub hat: usize,
    pub eyes: usize,
    pub prop: usize,
    pub mood: usize,
}
pub fn preset(i: usize) -> Look {
    Look {
        color: COLORS[i],
        hat: [1, 0, 2, 0][i],
        eyes: if i == 1 { 2 } else { 0 },
        prop: [0, 0, 1, 2][i],
        ..Default::default()
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Agent {
    pub id: u64,
    pub name: String,
    pub role: String,
    pub prompt: String,
    pub model: usize,
    pub skill: usize,
    #[serde(default)]
    pub custom_skill: Option<u64>,
    pub look: Look,
    pub pos: [f32; 2],
    pub visible: bool,
}
impl Agent {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            name: String::new(),
            role: String::new(),
            prompt: String::new(),
            model: 0,
            skill: 0,
            custom_skill: None,
            look: preset(3),
            pos: position(id),
            visible: true,
        }
    }
    pub fn validate(&mut self, agents: &[Agent]) -> Result<(), &'static str> {
        self.name = self.name.trim().to_owned();
        if self.name.is_empty() || self.name.chars().count() > 24 || self.name.contains('@') {
            return Err("Use 1–24 characters without @.");
        }
        if agents
            .iter()
            .any(|a| a.id != self.id && a.name.to_lowercase() == self.name.to_lowercase())
        {
            return Err("That name is already taken.");
        }
        Ok(())
    }
}
pub fn position(id: u64) -> [f32; 2] {
    match id {
        1 => [0.43, 0.25],
        2 => [0.83, 0.28],
        3 => [0.61, 0.81],
        4 => [0.88, 0.78],
        _ => [
            0.39 + (id as f32 * 0.317) % 0.57,
            0.1 + (id as f32 * 0.453) % 0.8,
        ],
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Message {
    pub from: u64,
    pub body: String,
    pub trace: String,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Thread {
    pub messages: Vec<Message>,
    pub draft: String,
    #[serde(default)]
    pub team_model: Option<usize>,
    #[serde(default)]
    pub effort: Effort,
}
impl Thread {
    pub fn push(&mut self, from: u64, body: impl Into<String>, trace: impl Into<String>) {
        self.messages.push(Message {
            from,
            body: body.into(),
            trace: trace.into(),
        });
        if self.messages.len() > 200 {
            self.messages.remove(0);
        }
    }
}
#[derive(Clone, Copy, Serialize, Deserialize, Default, Debug, PartialEq, Eq)]
pub enum UiMode {
    #[default]
    Alive,
    Low,
}

#[derive(Clone, Copy, Serialize, Deserialize, Default, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct HandoffState {
    pub panel: Option<usize>,
    pub selected: u64,
    pub hidden: bool,
}

pub fn handoff_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join("quel-ui-handoff.json")
}

impl HandoffState {
    pub fn save(&self) {
        let p = handoff_path();
        if let Ok(bytes) = serde_json::to_vec(self) {
            let _ = fs::write(p, bytes);
        }
    }
    pub fn take() -> Option<Self> {
        let p = handoff_path();
        let bytes = fs::read(&p).ok()?;
        let _ = fs::remove_file(&p);
        serde_json::from_slice(&bytes).ok()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CustomSkill {
    pub id: u64,
    pub name: String,
    pub description: String,
    pub instructions: String,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Endpoint {
    pub id: String,
    pub name: String,
    pub url: String,
    pub model: String,
    pub label: String,
    #[serde(skip)]
    pub key: String,
    #[serde(skip)]
    pub header: String,
}
fn enabled_models() -> [bool; MODELS.len()] {
    [true; MODELS.len()]
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct SocialPost {
    pub body: String,
    pub channel: String,
    pub day: String,
    pub approved: bool,
}
#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
pub enum Home {
    #[default]
    Social,
    Chat,
    Board,
}
#[derive(Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub home: Option<Home>,
    #[serde(default)]
    pub login: Option<String>,
    #[serde(default)]
    pub taste: crate::taste::Mind,
    #[serde(default)]
    pub channels: crate::channels::Workspace,
    #[serde(default = "crate::board::samples")]
    pub tickets: Vec<crate::board::Ticket>,
    #[serde(default)]
    pub posts: Vec<SocialPost>,
    #[serde(default)]
    pub voice: String,
    #[serde(default)]
    pub endpoints: Vec<Endpoint>,
    #[serde(default = "enabled_models")]
    pub enabled: [bool; MODELS.len()],
    pub version: u8,
    pub agents: Vec<Agent>,
    #[serde(default)]
    pub skills: Vec<CustomSkill>,
    #[serde(default = "first_skill_id")]
    pub next_skill: u64,
    pub next: u64,
    pub chats: BTreeMap<u64, Thread>,
    pub reduced: bool,
    pub show: bool,
    pub plugins: [bool; 3],
    pub default_model: usize,
    #[serde(default)]
    pub mode: UiMode,
    #[serde(default)]
    pub theme: ThemeMode,
}
fn first_skill_id() -> u64 {
    1
}

impl Default for State {
    fn default() -> Self {
        let agents = ["Core", "Scout", "Builder"]
            .iter()
            .enumerate()
            .map(|(i, n)| Agent {
                name: n.to_string(),
                role: ["Coordinator", "Researcher", "Coder"][i].into(),
                prompt: [
                    "Coordinate the team and plan launches.",
                    "Compare sources and summarize evidence.",
                    "Review code and test signup flows.",
                ][i]
                    .into(),
                look: preset(i),
                skill: i + 1,
                ..Agent::new(i as u64 + 1)
            })
            .collect();
        Self {
            version: 1,
            home: None,
            login: None,
            tickets: crate::board::samples(),
            channels: Default::default(),
            taste: Default::default(),
            agents,
            skills: Vec::new(),
            posts: vec![],
            voice: String::new(),
            next_skill: 1,
            next: 4,
            chats: BTreeMap::new(),
            show: true,
            reduced: false,
            plugins: [false; 3],
            default_model: 0,
            endpoints: vec![],
            enabled: enabled_models(),
            mode: UiMode::Alive,
            theme: ThemeMode::Dark,
        }
    }
}
pub fn path() -> PathBuf {
    let dir = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| ".".into()))
                .join(".local/share")
        });
    dir.join("quel/ui-v1.json")
}
impl State {
    pub fn load() -> Self {
        Self::load_from(path())
    }
    pub(crate) fn load_from(p: PathBuf) -> Self {
        let Ok(bytes) = fs::read(&p) else {
            return Self::default();
        };
        if let Ok(s) = serde_json::from_slice::<Self>(&bytes)
            && s.version == 1
            && s.agents.len() >= 3
            && s.default_model < MODELS.len()
            && s.chats
                .values()
                .all(|t| t.team_model.is_none_or(|i| i < MODELS.len()))
            && s.agents.iter().enumerate().all(|(i, a)| {
                a.id > 0
                    && a.id < s.next
                    && (i >= 3 || a.id == i as u64 + 1)
                    && a.skill < 5
                    && a.custom_skill
                        .is_none_or(|id| s.skills.iter().any(|skill| skill.id == id))
                    && a.model < MODELS.len()
                    && a.look.shape < 4
                    && a.look.hat < 4
                    && a.look.eyes < 3
                    && a.look.prop < 3
                    && a.look.mood < 3
                    && !s.agents[..i].iter().any(|b| b.id == a.id)
            })
            && s.skills.iter().all(|skill| {
                skill.id > 0 && skill.id < s.next_skill && !skill.name.trim().is_empty()
            })
            && !s
                .skills
                .iter()
                .enumerate()
                .any(|(i, a)| s.skills[..i].iter().any(|b| b.id == a.id))
        {
            return s;
        }
        let _ = fs::rename(
            &p,
            p.with_extension(format!("invalid-{}", std::process::id())),
        );
        Self::default()
    }
    pub fn save(&self) -> io::Result<()> {
        self.save_to(path())
    }
    pub(crate) fn save_to(&self, p: PathBuf) -> io::Result<()> {
        fs::create_dir_all(p.parent().unwrap())?;
        let tmp = p.with_extension("tmp");
        let mut opts = fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        use std::io::Write;
        opts.create(true)
            .truncate(true)
            .write(true)
            .open(&tmp)?
            .write_all(&serde_json::to_vec(self)?)?;
        fs::rename(tmp, p)
    }
}

pub struct Reply {
    pub context: String,
    pub chat: u64,
    pub from: u64,
    pub body: String,
    pub status: &'static str,
    pub settings: Option<(usize, Effort)>,
}
pub trait Backend {
    #[cfg(test)]
    fn send(&self, agents: &[Agent], channel: u64, text: &str) -> Vec<Reply> {
        self.send_with_context(agents, channel, text, &Default::default())
    }
    fn send_with_context(
        &self,
        agents: &[Agent],
        channel: u64,
        text: &str,
        context: &crate::vault::Attachment,
    ) -> Vec<Reply>;
}
pub fn mentioned_agent<'a>(agents: &'a [Agent], rest: &str) -> Option<&'a Agent> {
    let prefix = rest.chars().take(25).collect::<String>().to_lowercase();
    agents
        .iter()
        .filter(|a| {
            prefix
                .strip_prefix(&a.name.to_lowercase())
                .is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
        })
        .max_by_key(|a| a.name.len())
}

pub struct Mock;
impl Backend for Mock {
    fn send_with_context(
        &self,
        agents: &[Agent],
        channel: u64,
        text: &str,
        context: &crate::vault::Attachment,
    ) -> Vec<Reply> {
        let q = text.to_lowercase();
        let targets: Vec<_> = text
            .match_indices('@')
            .filter_map(|(i, _)| mentioned_agent(agents, &text[i + 1..]).map(|a| a.id))
            .collect();
        agents.iter().filter(|a|if targets.is_empty(){channel==0 || channel==a.id}else{targets.contains(&a.id)}).map(|a|{
 let launch=["launch","friday","signup","waitlist"].iter().any(|s|q.contains(s));
 let body=match (a.skill,launch){
 (1,true)=> "Invite beta users at 9 AM on Friday. Check signup errors before opening the public waitlist at noon.",
 (2,true)=> "Email brought 42 signups in our sample campaign, compared with 18 from social. Start with email.",
 (3,true)=> "I tested the demo signup form. Blank addresses are blocked and valid ones reach confirmation.",
 (1,_)=>"Start with one measurable outcome. Assign an owner, set a deadline and review the first draft together.",
 (2,_)=>"I’d compare the two strongest options by cost, reach and time. Which two should I use?",
 (3,_)=>"I’d test missing input, duplicate submissions and the success path first.",
 (4,_)=>"Draft — Meet your desktop team. Pick a mascot, give it a role and start a conversation.",
 _=>if a.prompt.is_empty(){"I’m ready. Pick a skill in my profile to try a sample task."}else{&a.prompt}
 };
 let preview=if context.summary.is_empty(){body.into()}else{format!("Stack for this task\n{}",context.summary)};
 Reply{context:context.instructions.clone(),chat:channel,from:a.id,body:preview,settings:None,status:["Typing","Planning","Researching","Testing","Writing"][a.skill]}
 }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_identity() {
        let mut a = Agent::new(4);
        let s = State::default();
        for n in [
            "",
            "   ",
            "  cOrE ",
            "@Invalid",
            "1234567890123456789012345",
        ] {
            a.name = n.into();
            assert!(a.validate(&s.agents).is_err());
        }
        a.name = "  Nova  ".into();
        a.validate(&s.agents).unwrap();
        assert_eq!(a.name, "Nova");
        assert!(s.agents[0].clone().validate(&s.agents).is_ok());
    }
    #[test]
    fn targeting() {
        let mut s = State::default();
        s.agents.push(Agent {
            name: "Scout One".into(),
            ..Agent::new(4)
        });
        for (channel, text, expected) in [
            (0, "@Scout ONE, @Builder @builder", vec![3, 4]),
            (0, "@sCoUt.", vec![2]),
            (0, "team", vec![1, 2, 3, 4]),
            (1, "@Scout", vec![2]),
            (1, "hello", vec![1]),
        ] {
            assert_eq!(
                Mock.send(&s.agents, channel, text)
                    .into_iter()
                    .map(|r| r.from)
                    .collect::<Vec<_>>(),
                expected
            );
        }
    }
    #[test]
    fn history_is_bounded_and_isolated() {
        let mut s = State::default();
        for i in 0..210 {
            s.chats.entry(2).or_default().push(2, i.to_string(), "");
        }
        assert_eq!(s.chats[&2].messages.len(), 200);
        assert_eq!(s.chats[&2].messages[0].body, "10");
        assert!(!s.chats.contains_key(&0));
    }
    #[test]
    fn model_preferences_are_backward_compatible() {
        let mut thread: Thread =
            serde_json::from_str(r#"{"messages":[],"draft":"hello"}"#).unwrap();
        assert_eq!(thread.team_model, None);
        assert_eq!(thread.effort, Effort::Medium);
        thread.team_model = Some(MODELS.len() - 1);
        thread.effort = Effort::High;
        let saved = serde_json::to_vec(&thread).unwrap();
        let read: Thread = serde_json::from_slice(&saved).unwrap();
        assert_eq!(read.team_model, thread.team_model);
        assert_eq!(read.effort, Effort::High);
        assert!(MODEL_PROVIDER.iter().all(|&i| i < PROVIDERS.len()));
    }
    #[test]
    fn old_state_defaults_custom_skill_fields() {
        let old = r#"{"version":1,"agents":[
            {"id":1,"name":"Core","role":"Coordinator","prompt":"","model":0,"skill":1,"look":{"shape":0,"color":[255,189,78],"hat":1,"eyes":0,"prop":0,"mood":0},"pos":[0.43,0.25],"visible":true},
            {"id":2,"name":"Scout","role":"Researcher","prompt":"","model":0,"skill":2,"look":{"shape":0,"color":[155,218,210],"hat":0,"eyes":2,"prop":0,"mood":0},"pos":[0.83,0.28],"visible":true},
            {"id":3,"name":"Builder","role":"Coder","prompt":"","model":0,"skill":3,"look":{"shape":0,"color":[189,173,245],"hat":2,"eyes":0,"prop":1,"mood":0},"pos":[0.61,0.81],"visible":true}],
            "next":4,"chats":{},"reduced":false,"show":true,"plugins":[false,false,false],"default_model":0}"#;
        let state: State = serde_json::from_str(old).unwrap();
        assert!(state.skills.is_empty());
        assert_eq!(state.next_skill, 1);
        assert!(state.agents.iter().all(|a| a.custom_skill.is_none()));
    }

    #[test]
    fn roundtrip() {
        let mut s = State::default();
        s.agents[1].look = Look {
            color: [75, 12, 123],
            mood: 2,
            eyes: 1,
            hat: 1,
            shape: 2,
            prop: 2,
        };
        s.agents[1].model = 3;
        s.agents[1].visible = false;
        s.plugins[0] = true;
        s.chats.entry(2).or_default().draft = "test".into();
        let read: State = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(read.agents[1].look, s.agents[1].look);
        assert_eq!(read.agents[1].model, 3);
        assert!(read.plugins[0]);
        assert!(!read.agents[1].visible);
        assert_eq!(read.chats[&2].draft, "test");
    }
    #[test]
    fn skill_changes_response() {
        let mut s = State::default();
        let first = Mock.send(&s.agents, 2, "launch");
        s.agents[1].skill = 3;
        assert_ne!(first[0].body, Mock.send(&s.agents, 2, "launch")[0].body);
    }
}
