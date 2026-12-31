/** What the terminal can say. It is a list, not an AI. */
const REPO = "https://github.com/Sived80/toktach";
export const DOWNLOAD = { text: "Download for Windows", href: `${REPO}/releases/latest/download/TokTach-setup.exe` };

export const ANSWERS = [
  { ask: "Where am I?", words: /where|what is this|who|hello|^hi\b|help/i, say: "At a desk with TokTach on it. TokTach is the small bar at the edge of the screen: it shows how much of your AI limits you have used. Every question you ask here uses some. Watch it fill up, and the wall behind me too." },
  { ask: "What does the bar show?", words: /\bbar\b|show|see|limit|panel|dashboard/i, say: "One number for each AI. Point at it, or tap it, to see the 5-hour and weekly limits and when they reset. The white mark is the time gone by: if the colour is ahead of it, you are going too fast." },
  { ask: "Which AIs does it know?", words: /which|claude|codex|openai|gpt|gemini|antigravity|ollama|support|\bais?\b/i, say: "Claude and Codex, in the terminal and in their apps. Antigravity, only from the terminal. And Ollama, with the models it has in memory." },
  { ask: "Do I have to log in?", words: /log ?in|sign|account|key|password|token|credential/i, say: "No. It asks the programs you already have, or reads what they save on your PC. It never reads your passwords or keys, and asking uses no tokens." },
  { ask: "What does it send?", words: /send|data|privacy|telemetry|track|spy|safe/i, say: "Nothing about you. There is no telemetry and no server. It goes online for updates, and you can turn that off. Your AI programs contact their own service when it asks them for your limits.", link: { text: "Privacy in detail", href: `${REPO}/blob/main/PRIVACY.md` } },
  { ask: "What does it cost?", words: /cost|free|price|pay|money|licen[cs]e|open source/i, say: "Nothing. It is free and open source, under the GPL.", link: { text: "Source code", href: REPO } },
  { ask: "Is it official?", words: /official|approved|allowed|ban|terms|legal|risk/i, say: "No, it is an independent project, and the makers of these AIs have not approved it. Some of their terms restrict automated access, so one of them could object or limit an account, even if that is unlikely.", link: { text: "How often it asks", href: `${REPO}/blob/main/docs/supported-ais.md#how-often-it-asks` } },
  { ask: "Mac or Linux?", words: /mac|linux|system|phone|android/i, say: "Windows for now. On Linux it passes its tests, but nobody has tried it on a real desktop yet. No Mac version." },
  { ask: "How do I get it?", words: /get|install|download|how|warn|exe/i, say: "Download it and open it. Windows may warn you, because the installer has no paid certificate: press More info, then Run anyway.", link: DOWNLOAD },
];

export const UNKNOWN = "I'm not an AI, just a page with a few answers, and I don't have one for that. It used some of your limit anyway. Sounds familiar?";
