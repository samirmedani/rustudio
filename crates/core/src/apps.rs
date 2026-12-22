//! Guesses which group a program belongs to. A wrong guess costs one click, so the lists stay
//! short: well-known programs, and the folders where stores install games.

use crate::settings::Group;

const CHAT: [&str; 22] = [
    "discord",
    "discordcanary",
    "discordptb",
    "vesktop",
    "ts3client_win64",
    "ts3client_win32",
    "teamspeak",
    "ms-teams",
    "teams",
    "zoom",
    "skype",
    "slack",
    "mumble",
    "telegram",
    "whatsapp",
    "whatsapp.root",
    "signal",
    "guilded",
    "element",
    "webex",
    "facetime",
    "viber",
];

const MEDIA: [&str; 36] = [
    "spotify",
    "deezer",
    "applemusic",
    "amplibraryagent",
    "itunes",
    "tidal",
    "tidalplayer",
    "qobuz",
    "foobar2000",
    "musicbee",
    "aimp",
    "winamp",
    "amazon music",
    "youtube music",
    "youtube music desktop app",
    "ytmdesktop",
    "cider",
    "soundcloud",
    "audirvana",
    "vlc",
    "mpc-hc64",
    "mpc-be64",
    "mpv",
    "potplayermini64",
    "plex",
    "plexamp",
    "microsoft.media.player",
    "music.ui",
    "video.ui",
    "netflix",
    "disneyplus",
    "chrome",
    "msedge",
    "firefox",
    "brave",
    "opera",
];

const GAME_FOLDERS: [&str; 12] = [
    r"\steamapps\common\",
    r"\epic games\",
    r"\riot games\",
    r"\xboxgames\",
    r"\gog galaxy\games\",
    r"\gog games\",
    r"\ubisoft game launcher\games\",
    r"\ea games\",
    r"\origin games\",
    r"\rockstar games\",
    r"\battlestate games\",
    r"\amazon games\library\",
];

const GAMES: [&str; 7] =
    ["javaw", "minecraft.windows", "overwatch", "wow", "diablo iv", "robloxplayerbeta", "gta5"];

/// Programs that live in game folders without being games.
const NOT_GAMES: [&str; 10] = [
    "steam",
    "steamwebhelper",
    "riotclientservices",
    "riotclientux",
    "riotclientuxrender",
    "epicgameslauncher",
    "epicwebhelper",
    "crashreportclient",
    "unrealeditor",
    "wallpaper64",
];

/// Sounds of Windows itself, which belong to no program.
pub const SYSTEM: &str = "windows";

/// Name used for a program everywhere in Rustudio: its file name, in lower case.
pub fn key(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase()
}

const HOME: &str = "%USERPROFILE%";

/// Path as it is stored: without the folder of the person, which carries their name.
pub fn folded(path: &str, home: &str) -> String {
    let inside = path.get(..home.len()).is_some_and(|start| start.eq_ignore_ascii_case(home));
    if home.is_empty() || !inside { path.to_owned() } else { format!("{HOME}{}", &path[home.len()..]) }
}

/// The same path on this computer.
pub fn unfolded(path: &str, home: &str) -> String {
    path.strip_prefix(HOME).map_or_else(|| path.to_owned(), |rest| format!("{home}{rest}"))
}

/// Name shown to a person. `description` is what the program says about itself.
pub fn title(path: &str, description: Option<&str>) -> String {
    let lower = path.to_lowercase();
    // Games rarely describe themselves well, but stores name their folders after them.
    let folder = GAME_FOLDERS.iter().find_map(|f| {
        let at = lower.find(f)? + f.len();
        path.get(at..)?.split_once('\\').map(|(name, _)| name)
    });
    if guess(path) == Group::Games
        && let Some(folder) = folder
    {
        return folder.to_owned();
    }
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let stem = if lower.ends_with(".exe") { &file[..file.len() - 4] } else { file };
    match description.map(str::trim).filter(|d| !d.is_empty()) {
        Some(text) if !text.eq_ignore_ascii_case(file) => text.to_owned(),
        _ => {
            let mut chars = stem.chars();
            chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
        }
    }
}

pub fn guess(path: &str) -> Group {
    let path = path.to_lowercase();
    let file = path.rsplit(['\\', '/']).next().unwrap_or(&path);
    let name = file.strip_suffix(".exe").unwrap_or(file);
    if CHAT.contains(&name) {
        Group::Chat
    } else if MEDIA.contains(&name) {
        Group::Media
    } else if NOT_GAMES.contains(&name) || path.contains(r"\epic games\ue_") {
        Group::Other
    } else if GAMES.contains(&name) || GAME_FOLDERS.iter().any(|f| path.contains(f)) {
        Group::Games
    } else {
        Group::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_path_does_not_carry_the_name_of_the_person() {
        let (home, path) = (r"C:\Users\You", r"c:\users\you\AppData\Local\App\App.exe");
        assert_eq!(folded(path, home), r"%USERPROFILE%\AppData\Local\App\App.exe");
        assert_eq!(unfolded(&folded(path, home), home), r"C:\Users\You\AppData\Local\App\App.exe");
        for other in [r"C:\Windows\notepad.exe", "app.exe", ""] {
            assert_eq!((folded(other, home), unfolded(other, home)), (other.to_owned(), other.to_owned()));
        }
        assert_eq!(folded(path, ""), path);
        assert_eq!(key(&folded(path, home)), "app.exe");
    }

    #[test]
    fn well_known_programs_find_their_group() {
        for (path, group) in [
            (r"C:\Users\you\AppData\Local\Discord\app-1.0\Discord.exe", Group::Chat),
            (r"C:\Users\you\AppData\Roaming\Spotify\Spotify.exe", Group::Media),
            (r"C:\Program Files\Google\Chrome\Application\chrome.exe", Group::Media),
            (r"D:\SteamLibrary\steamapps\common\Hades\Hades.exe", Group::Games),
            (
                r"C:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe",
                Group::Games,
            ),
            (r"C:\Riot Games\Riot Client\RiotClientServices.exe", Group::Other),
            (r"C:\Program Files\Epic Games\UE_5.4\Engine\Binaries\Win64\UnrealEditor.exe", Group::Other),
            (r"C:\Windows\System32\notepad.exe", Group::Other),
            ("", Group::Other),
        ] {
            assert_eq!(guess(path), group, "{path}");
        }
    }

    #[test]
    fn a_program_has_a_readable_name() {
        let hades = r"D:\SteamLibrary\steamapps\common\Hades II\Ship\Hades2.exe";
        assert_eq!(title(hades, Some("BootstrapPackagedGame")), "Hades II");
        assert_eq!(title(r"C:\X\chrome.exe", Some("Google Chrome")), "Google Chrome");
        assert_eq!(title(r"C:\X\player.EXE", Some(" ")), "Player");
        assert_eq!(title(r"C:\X\player.exe", Some("player.exe")), "Player");
        assert_eq!(title(r"C:\Riot Games\Riot Client\RiotClientServices.exe", None), "RiotClientServices");
        assert_eq!(title("", None), "");
    }

    #[test]
    fn a_program_is_known_by_its_file_name() {
        assert_eq!(key(r"C:\Program Files\X\Game.EXE"), "game.exe");
        assert_eq!(key("already.exe"), "already.exe");
    }
}
