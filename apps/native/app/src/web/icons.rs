// Exported from the web client. Do not edit.
// Run `npm run export:native -w @voxly/web` after changing the web client.

use crate::look::Icon;

pub const ARROW: Icon = Icon("arrow");
pub const BELL: Icon = Icon("bell");
pub const BELL_OFF: Icon = Icon("bell-off");
pub const CAMERA: Icon = Icon("camera");
pub const CAMERA_OFF: Icon = Icon("camera-off");
pub const CHAT: Icon = Icon("chat");
pub const CHEVRON_DOWN: Icon = Icon("chevron-down");
pub const CHEVRON_RIGHT: Icon = Icon("chevron-right");
pub const CHEVRON_UP: Icon = Icon("chevron-up");
pub const CLOSE: Icon = Icon("close");
pub const COPY: Icon = Icon("copy");
pub const CROWN: Icon = Icon("crown");
pub const DESKTOP_APP: Icon = Icon("desktop-app");
pub const DOWNLOAD: Icon = Icon("download");
pub const EDIT: Icon = Icon("edit");
pub const EMOJI: Icon = Icon("emoji");
pub const EXTERNAL_LINK: Icon = Icon("external-link");
pub const EYE: Icon = Icon("eye");
pub const EYE_OFF: Icon = Icon("eye-off");
pub const GEAR: Icon = Icon("gear");
pub const GRIP: Icon = Icon("grip");
pub const HANG_UP: Icon = Icon("hang-up");
pub const HASH: Icon = Icon("hash");
pub const HEADSET: Icon = Icon("headset");
pub const HEADSET_OFF: Icon = Icon("headset-off");
pub const HOME: Icon = Icon("home");
pub const INFO_CIRCLE: Icon = Icon("info-circle");
pub const KEYBOARD: Icon = Icon("keyboard");
pub const LEAVE: Icon = Icon("leave");
pub const LINK: Icon = Icon("link");
pub const LIST: Icon = Icon("list");
pub const LOCK: Icon = Icon("lock");
pub const MAXIMIZE: Icon = Icon("maximize");
pub const MENU: Icon = Icon("menu");
pub const MIC: Icon = Icon("mic");
pub const MIC_OFF: Icon = Icon("mic-off");
pub const MINIMIZE: Icon = Icon("minimize");
pub const MORE: Icon = Icon("more");
pub const MUSIC: Icon = Icon("music");
pub const PAUSE: Icon = Icon("pause");
pub const PLAY: Icon = Icon("play");
pub const PLAYING: Icon = Icon("playing");
pub const PLUS: Icon = Icon("plus");
pub const PROFILE: Icon = Icon("profile");
pub const PUSH_PIN: Icon = Icon("push-pin");
pub const REFRESH: Icon = Icon("refresh");
pub const REPLY: Icon = Icon("reply");
pub const SCREEN: Icon = Icon("screen");
pub const SCREEN_OFF: Icon = Icon("screen-off");
pub const SHIELD: Icon = Icon("shield");
pub const SKIP: Icon = Icon("skip");
pub const SPEAKER: Icon = Icon("speaker");
pub const TRASH: Icon = Icon("trash");
pub const USER_PLUS: Icon = Icon("user-plus");
pub const USERS: Icon = Icon("users");
pub const VOLUME: Icon = Icon("volume");
pub const NOTICE_DANGER: Icon = Icon("notice-danger");
pub const NOTICE_WARNING: Icon = Icon("notice-warning");
pub const NOTICE_SUCCESS: Icon = Icon("notice-success");
pub const NOTICE_NEUTRAL: Icon = Icon("notice-neutral");
pub const BRAND_ON_LIGHT: Icon = Icon("brand-on-light");
pub const BRAND_ON_DARK: Icon = Icon("brand-on-dark");

pub const FILES: &[(&str, &[u8])] = &[
    ("arrow", include_bytes!("icons/arrow.svg")),
    ("bell", include_bytes!("icons/bell.svg")),
    ("bell-off", include_bytes!("icons/bell-off.svg")),
    ("camera", include_bytes!("icons/camera.svg")),
    ("camera-off", include_bytes!("icons/camera-off.svg")),
    ("chat", include_bytes!("icons/chat.svg")),
    ("chevron-down", include_bytes!("icons/chevron-down.svg")),
    ("chevron-right", include_bytes!("icons/chevron-right.svg")),
    ("chevron-up", include_bytes!("icons/chevron-up.svg")),
    ("close", include_bytes!("icons/close.svg")),
    ("copy", include_bytes!("icons/copy.svg")),
    ("crown", include_bytes!("icons/crown.svg")),
    ("desktop-app", include_bytes!("icons/desktop-app.svg")),
    ("download", include_bytes!("icons/download.svg")),
    ("edit", include_bytes!("icons/edit.svg")),
    ("emoji", include_bytes!("icons/emoji.svg")),
    ("external-link", include_bytes!("icons/external-link.svg")),
    ("eye", include_bytes!("icons/eye.svg")),
    ("eye-off", include_bytes!("icons/eye-off.svg")),
    ("gear", include_bytes!("icons/gear.svg")),
    ("grip", include_bytes!("icons/grip.svg")),
    ("hang-up", include_bytes!("icons/hang-up.svg")),
    ("hash", include_bytes!("icons/hash.svg")),
    ("headset", include_bytes!("icons/headset.svg")),
    ("headset-off", include_bytes!("icons/headset-off.svg")),
    ("home", include_bytes!("icons/home.svg")),
    ("info-circle", include_bytes!("icons/info-circle.svg")),
    ("keyboard", include_bytes!("icons/keyboard.svg")),
    ("leave", include_bytes!("icons/leave.svg")),
    ("link", include_bytes!("icons/link.svg")),
    ("list", include_bytes!("icons/list.svg")),
    ("lock", include_bytes!("icons/lock.svg")),
    ("maximize", include_bytes!("icons/maximize.svg")),
    ("menu", include_bytes!("icons/menu.svg")),
    ("mic", include_bytes!("icons/mic.svg")),
    ("mic-off", include_bytes!("icons/mic-off.svg")),
    ("minimize", include_bytes!("icons/minimize.svg")),
    ("more", include_bytes!("icons/more.svg")),
    ("music", include_bytes!("icons/music.svg")),
    ("pause", include_bytes!("icons/pause.svg")),
    ("play", include_bytes!("icons/play.svg")),
    ("playing", include_bytes!("icons/playing.svg")),
    ("plus", include_bytes!("icons/plus.svg")),
    ("profile", include_bytes!("icons/profile.svg")),
    ("push-pin", include_bytes!("icons/push-pin.svg")),
    ("refresh", include_bytes!("icons/refresh.svg")),
    ("reply", include_bytes!("icons/reply.svg")),
    ("screen", include_bytes!("icons/screen.svg")),
    ("screen-off", include_bytes!("icons/screen-off.svg")),
    ("shield", include_bytes!("icons/shield.svg")),
    ("skip", include_bytes!("icons/skip.svg")),
    ("speaker", include_bytes!("icons/speaker.svg")),
    ("trash", include_bytes!("icons/trash.svg")),
    ("user-plus", include_bytes!("icons/user-plus.svg")),
    ("users", include_bytes!("icons/users.svg")),
    ("volume", include_bytes!("icons/volume.svg")),
    ("notice-danger", include_bytes!("icons/notice-danger.svg")),
    ("notice-warning", include_bytes!("icons/notice-warning.svg")),
    ("notice-success", include_bytes!("icons/notice-success.svg")),
    ("notice-neutral", include_bytes!("icons/notice-neutral.svg")),
    ("brand-on-light", include_bytes!("icons/brand-on-light.svg")),
    ("brand-on-dark", include_bytes!("icons/brand-on-dark.svg")),
];
