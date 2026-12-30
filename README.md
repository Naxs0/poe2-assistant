# PoE2 Assistant

**English** · [Español](README.es.md)

A small assistant that tells you what to do next while you play Path of Exile 2, following the build guide you like. It works with any class and any build, in English and in Spanish.

## ⬇ [Download PoE2-Assistant.zip](https://github.com/Naxs0/poe2-assistant/releases/latest/download/PoE2-Assistant.zip)

Windows 10 or 11 (64-bit) · Free and complete · [Buy me a coffee](https://ko-fi.com/naxs0)

Don't use the green **Code** button: it only downloads the source code, without the program (`PoE2 Assistant.exe`).

![The passive tree of the game with a gold ring around Nimble Hands, the next point of the guide, and a notice that says: You got one point](docs/tree-en.jpg)

[![The whole passive tree, three gold lights and the question: Where do they go? Press to watch the video](docs/video-en.jpg)](https://naxs0.github.io/poe2-assistant/)

**[See it in 30 seconds](https://naxs0.github.io/poe2-assistant/)**, with sound. It's an animation, made with real captures of the game and with the assistant's own marks, notices and voices.

## What it does

- **Passive tree.** When you get a point, it tells you where your guide wants it. Open the tree, press `Ctrl+Alt+W`, and a gold ring marks the exact spot. It also copies what to search for: paste it into the tree's search box with `Ctrl+V`.
- **Gems.** It tells you which skills and supports to use, in what order, and what you're missing for each one. While you cut a gem, `Ctrl+Alt+E` marks the one to pick.
- **Items.** Copy an item in the game with `Ctrl+C` and it compares it with what you're wearing: damage, toughness and resistances, worked out for your build. Uniques, currency and essences also get a rough price. If it's a quest item, it tells you where to take it, what to do with it there and what you get.
- **Campaign.** In each new area it tells you what to do there, what that spot is called on your map, what reward it has and where to go next. It also remembers the permanent bonuses you skipped, and reminds you when you're back in that area.
- **Loot filter.** It makes an item filter for your guide, with sounds for the things that matter.
- **Voice.** It can say everything out loud with a natural voice, so you don't have to take your eyes off the fight.

![Six notices from the assistant: where your new point goes, which gem to cut, where to take a quest item, gloves that are better than yours, what to do in the area you just entered, and a reward you left behind](docs/cards-en.png)

It only advises: it never plays for you.

## How to start

1. [Download the zip](https://github.com/Naxs0/poe2-assistant/releases/latest/download/PoE2-Assistant.zip) and extract it into a folder of its own, for example `C:\PoE2 Assistant`. Not inside *Program Files*: it has to be able to update itself.
2. Open `PoE2 Assistant.exe`. Windows may warn you that it doesn't know the app, because it has no paid signature: choose **More info → Run anyway**. (If your Windows 11 has *Smart App Control* on, it may block it, with no way to allow just this app.)
3. The first time, it downloads what weighs the most: Path of Building and the voice (about 160 MB in English, 110 MB in Spanish). It only happens once.
4. **Load your guide.** Paste the link of a [Maxroll](https://maxroll.gg/poe2/build-guides) guide, or a Path of Building link or code from anywhere, or open a build you downloaded (a `.build` file, like the ones from Mobalytics). The loot filter can be made in the same window; then choose it in the game's options.
5. **Connect your account**, so it can see what you're wearing. Right-click the assistant's icon, next to the clock, and choose **Connect my account...**. Path of Building opens: in *Import/Export Build*, press *Authorize with Path of Exile*, log in on the official website and close Path of Building. The game asks for this again every 7 days.
6. **Play.** The assistant turns on and off with the game. To have it always ready, turn on **Start with Windows** in its menu.

## Shortcuts

| Keys | What for |
| --- | --- |
| `Ctrl+C` over an item | Is this item any good for me? If it's a quest item, where does it go? |
| `Ctrl+Alt+Q` | What do I do now? |
| `Ctrl+Alt+W` | Where does my point go? |
| `Ctrl+Alt+E` | Which skills do I use? |
| `Ctrl+Alt+R` | How am I doing? |
| `Ctrl+Alt+A` | See the shortcuts |
| `Ctrl+Alt+S` | Repeat the last notice |
| `Ctrl+Alt+D` | Mute or unmute the voice |

On keyboards where `AltGr+Q` types @, it still does in every other program; if you also need it in the game's chat, change that shortcut.

You can change them all in the icon's menu. There you also choose which notices you want, the voice and its volume, the language, and where the notices appear and how see-through they are.

## Good to know

- **The game has to be in English or Spanish.** The assistant follows the language of the game.
- **You don't see the notices over the game?** Set the display mode to *Windowed Fullscreen*.
- **Screen size.** It's made for 1920×1080 and up. On smaller screens it can miss some names while you cut gems. If a mark is out of place on yours, [tell me](https://github.com/Naxs0/poe2-assistant/issues/new/choose) your resolution.
- **Two modes.** *I'mFast*, written in Rust, is the one it starts with: faster and lighter. *Normal* is the original, written in Python, and gives the same answers; it needs [Python 3](https://www.python.org/downloads/) with `pip install numpy scipy pillow`. You switch between them in the menu.
- **It updates itself** when you open it, without asking and without bothering you. It only tells you when there is something big and new. Every update is signed, and if a version doesn't start, the previous one comes back by itself. You can turn this off in the menu.
- **It isn't perfect.** Damage and toughness are Path of Building's estimates, and guides aren't always complete. If it says something wrong, [tell me](https://github.com/Naxs0/poe2-assistant/issues/new/choose): what it said and what it should have said.
- **Your guides and settings don't get lost.** A copy is kept in your Windows user, in `%APPDATA%\PoE2 Assistant`: if you download the assistant again into another folder, you carry on where you left off.
- **To remove it**, close it and delete its folder and `%APPDATA%\PoE2 Assistant`. If you turned on *Start with Windows*, turn it off first.

## What it reads, and what it doesn't do

It reads:

- **your character** (gear, gems and passives), with your permission and through the official login;
- **the game's log** (`Client.txt`), to know your area and your level;
- **the text you copy** while the game is open: if it's an item, it answers; if it isn't, it ignores it and doesn't keep it;
- **one picture of the game**, only when you press `Ctrl+Alt+W` or `Ctrl+Alt+E`, to find the spot to mark. It is looked at on your PC and it isn't kept.

It doesn't press keys or click for you, it doesn't read the game's memory, and it doesn't change the game's files. The only thing it adds is your loot filter, in the game's folder for filters.

There are no servers of mine and no statistics: nothing about you is sent to me. It connects to pathofexile.com for your character, to the page of the guide you paste (and to Maxroll, if your guide doesn't say how to level up), to GitHub for updates and prices, to Hugging Face for the voices, and to poe2db.tw for the official names of new gems and passives.

### Your account

Grinding Gear Games isn't registering new apps at the moment, so the assistant reads your character through [Path of Building Community](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2), which is registered. You log in with it, and the assistant uses that same permission. That's why the login page says "Path of Building".

- The assistant never sees your password.
- The permission is the one Path of Building always asks for: your profile, leagues, characters and trade. The assistant only uses it to read your characters.
- It is saved only on your PC: in `pob\Settings.xml`, which you shouldn't share, and in the copy in your Windows user, where it is encrypted.
- Each request says that it comes from this assistant, and it respects the limits that the game's servers set.

If Grinding Gear Games or the people behind Path of Building would rather it worked in another way, I'll change it.

> This product isn't affiliated with or endorsed by Grinding Gear Games in any way.

## Support it

It's free, and nothing is kept back for those who donate. If it helps you, you can [buy me a coffee on Ko-fi](https://ko-fi.com/naxs0). Thank you!

## Credits and license

Made by **NAXSO**. It stands on the work of many others, above all Path of Building Community and Piper: they are all in [CREDITS.md](CREDITS.md).

[GPL-3.0](LICENSE): you can use it, share it and change it, as long as you keep the credit and what you publish stays open under the same license.

<details>
<summary><b>For developers</b></summary>

<br>

| Folder | What's inside |
| --- | --- |
| `app/` | The icon next to the clock, the windows, the shortcuts and the updater (C#) |
| `imfast/` | I'mFast mode (Rust) |
| `asistente/` | Normal mode (Python; the code is in Spanish) |
| `motor/` | The bridge to Path of Building, which does the math (Lua). Both modes use it |
| `datos/` | Names, campaign and translations |
| `herramientas/` | What makes and publishes a version, and what reads the prices once an hour for everyone |

**To build it** you need Windows and [Rust](https://rustup.rs):

1. `powershell -ExecutionPolicy Bypass -File app\compilar.ps1` makes the app with the compiler that comes with Windows.
2. `cargo build --release` inside `imfast`, and copy `imfast.exe` from `target\release` to `imfast\`.
3. Open the app. It downloads Path of Building and the voice by itself.

While you change things, turn off **Update by itself** in the menu, or the next version will replace your files.

**To add a language to the app**, translate `datos/idiomas/en.json` into a new file with the code of your language. Whatever you leave out appears in Spanish, the original.

</details>
