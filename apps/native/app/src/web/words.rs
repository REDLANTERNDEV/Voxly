// Exported from the web client. Do not edit.
// Run `npm run export:native -w @voxly/web` after changing the web client.

use crate::words::Word;

pub const CHAT_EMOJI_PICKER: Word = Word { en: "Choose an emoji", tr: "Emoji seç" };
pub const CHAT_EMOJI_SEARCH: Word = Word { en: "Search emojis", tr: "Emoji ara" };
pub const CHAT_EMOJI_CATEGORIES: Word = Word { en: "Emoji categories", tr: "Emoji kategorileri" };
pub const CHAT_EMOJI_PREVIEW: Word = Word { en: "{en}", tr: "{tr}" };
pub const CHAT_EMOJI_PREVIEW_HINT: Word = Word { en: "Point at an emoji to see its name", tr: "Adını görmek için bir emojinin üzerine gel" };
pub const CHAT_EMOJI_RECENT: Word = Word { en: "Recently used", tr: "Son kullanılanlar" };
pub const CHAT_EMOJI_TRAVEL: Word = Word { en: "Travel & places", tr: "Seyahat ve yerler" };
pub const CHAT_EMOJI_FACES: Word = Word { en: "Faces", tr: "Yüzler" };
pub const CHAT_EMOJI_GESTURES: Word = Word { en: "People & gestures", tr: "İnsanlar ve işaretler" };
pub const CHAT_EMOJI_SYMBOLS: Word = Word { en: "Hearts & symbols", tr: "Kalpler ve simgeler" };
pub const CHAT_EMOJI_ACTIVITIES: Word = Word { en: "Activities", tr: "Etkinlikler" };
pub const CHAT_EMOJI_NATURE: Word = Word { en: "Nature & weather", tr: "Doğa ve hava" };
pub const CHAT_EMOJI_FOOD: Word = Word { en: "Food & drink", tr: "Yiyecek ve içecek" };
pub const CHAT_EMOJI_OBJECTS: Word = Word { en: "Objects", tr: "Nesneler" };
pub const CHAT_ADD_EMOJI: Word = Word { en: "Add emoji", tr: "Emoji ekle" };
pub const CHAT_NO_RESULTS: Word = Word { en: "No matches", tr: "Eşleşme yok" };
pub const CHAT_MENTION_PEOPLE: Word = Word { en: "Mention a person", tr: "Bir kişiyi etiketle" };
pub const CHAT_OWNER: Word = Word { en: "Server owner", tr: "Sunucu sahibi" };
pub const CHAT_MEMBER: Word = Word { en: "Member", tr: "Üye" };
pub const CHAT_ONLINE: Word = Word { en: "Online", tr: "Çevrimiçi" };
pub const CHAT_OFFLINE: Word = Word { en: "Offline", tr: "Çevrimdışı" };
pub const CHAT_EVERYONE_HELP: Word = Word { en: "All active members", tr: "Tüm aktif üyeler" };
pub const CHAT_HERE_HELP: Word = Word { en: "Members online when sent", tr: "Gönderildiğinde çevrimiçi olan üyeler" };
pub const PROFILE_CARD_OPEN: Word = Word { en: "Profile", tr: "Profil" };
pub const PROFILE_CARD_ACCOUNT_NICKNAME: Word = Word { en: "Account nickname", tr: "Hesap takma adı" };
pub const PROFILE_CARD_MENTION: Word = Word { en: "Mention", tr: "Etiketle" };
pub const PROFILE_CARD_COPY_CODE: Word = Word { en: "Copy code", tr: "Kodu kopyala" };
pub const PROFILE_CARD_MEMBER_SINCE: Word = Word { en: "Member since", tr: "Üyelik tarihi" };
pub const PROFILE_CARD_MUTUAL_SERVERS: Word = Word { en: "Mutual servers ({count})", tr: "Ortak sunucular ({count})" };
pub const PROFILE_CARD_LOAD_FAILED: Word = Word { en: "Could not load. Try again", tr: "Yüklenemedi. Tekrar dene" };
pub const CHAT_PIN_NOTICE: Word = Word { en: "{nickname} pinned {message} to this channel. See all {pins}.", tr: "{nickname} bu kanala {message} sabitledi. Tüm {pins} gör." };
pub const CHAT_PIN_NOTICE_MESSAGE: Word = Word { en: "a message", tr: "bir mesaj" };
pub const CHAT_PIN_NOTICE_PINS: Word = Word { en: "pinned messages", tr: "sabitlenmiş mesajları" };
pub const CHAT_PIN_QUOTE: Word = Word { en: "pinned a message", tr: "bir mesaj sabitledi" };
pub const CHAT_PIN_CONFIRM_TITLE: Word = Word { en: "Pin this message?", tr: "Bu mesaj sabitlensin mi?" };
pub const CHAT_PIN_CONFIRM_COPY: Word = Word { en: "Everyone who can read this channel will find it in the pinned messages.", tr: "Bu kanalı okuyabilen herkes onu sabitlenmiş mesajlarda bulur." };
pub const CHAT_PIN_CONFIRM: Word = Word { en: "Pin it", tr: "Sabitle" };
pub const CHAT_UNPIN_CONFIRM_TITLE: Word = Word { en: "Unpin this message?", tr: "Mesajın sabitlemesi kaldırılsın mı?" };
pub const CHAT_UNPIN_CONFIRM_COPY: Word = Word { en: "The message stays in the channel but leaves the pinned messages.", tr: "Mesaj kanalda kalır ama sabitlenmiş mesajlardan çıkar." };
pub const CHAT_UNPIN_CONFIRM: Word = Word { en: "Unpin it", tr: "Sabitlemeyi kaldır" };
pub const CHAT_PIN_SHIFT_TIP: Word = Word { en: "Hold Shift while choosing to skip this step.", tr: "Bu adımı atlamak için seçerken Shift tuşunu basılı tut." };
pub const CHAT_UNPIN_FOR: Word = Word { en: "Unpin {nickname}'s message", tr: "{nickname} adlı kişinin mesajının sabitlemesini kaldır" };
pub const CHAT_PINS_TIP: Word = Word { en: "Members who can manage messages pin one from its menu.", tr: "Mesajları yönetebilen üyeler, mesajın menüsünden sabitler." };
pub const CHAT_JUMP: Word = Word { en: "Jump", tr: "Git" };
pub const CHAT_JUMP_FOR: Word = Word { en: "Jump to {nickname}'s message", tr: "{nickname} adlı kişinin mesajına git" };
pub const CHAT_FORMER_MEMBER: Word = Word { en: "Former member", tr: "Eski üye" };
pub const CHAT_REACTION_LIMIT: Word = Word { en: "A message can have up to 8 different reaction emojis. You can still join an existing reaction.", tr: "Bir mesajda en fazla 8 farklı tepki emojisi bulunabilir. Mevcut bir tepkiye hâlâ katılabilirsin." };
pub const CHAT_ACTION_FAILED: Word = Word { en: "The action could not be completed. Try again.", tr: "İşlem tamamlanamadı. Tekrar dene." };
pub const CHAT_REACTIONS: Word = Word { en: "Message reactions", tr: "Mesaj tepkileri" };
pub const CHAT_REMOVE_OWN_REACTION: Word = Word { en: "Remove your {emoji} reaction ({count} reactions)", tr: "Kendi {emoji} tepkini kaldır ({count} tepki)" };
pub const CHAT_ADD_REACTION: Word = Word { en: "Add {emoji} reaction ({count} reactions)", tr: "{emoji} tepkisi ekle ({count} tepki)" };
pub const CHAT_REACTION_DETAILS: Word = Word { en: "People who reacted with {emoji}", tr: "{emoji} tepkisi veren kişiler" };
pub const CHAT_ADD_REACTION_PICKER: Word = Word { en: "Add a reaction", tr: "Tepki ekle" };
pub const CHAT_QUICK_REACT: Word = Word { en: "React with {emoji}", tr: "{emoji} ile tepki ver" };
pub const CHAT_QUICK_UNREACT: Word = Word { en: "Remove your {emoji} reaction", tr: "{emoji} tepkini kaldır" };
pub const CHAT_MESSAGE_TOOLBAR: Word = Word { en: "Actions for {nickname}'s message", tr: "{nickname} adlı kişinin mesajı için işlemler" };
pub const CHAT_NO_REACTIONS: Word = Word { en: "No reactions remain.", tr: "Tepki kalmadı." };
pub const CHAT_CLEAR_EMOJI_REACTIONS: Word = Word { en: "Remove all {emoji} reactions", tr: "Tüm {emoji} tepkilerini kaldır" };
pub const CHAT_CLEAR_ALL_REACTIONS: Word = Word { en: "Remove all reactions", tr: "Tüm tepkileri kaldır" };
pub const CHAT_PIN: Word = Word { en: "Pin message", tr: "Mesajı sabitle" };
pub const CHAT_UNPIN: Word = Word { en: "Unpin message", tr: "Sabitlemeyi kaldır" };
pub const CHAT_PINS: Word = Word { en: "Pinned messages", tr: "Sabitlenmiş mesajlar" };
pub const CHAT_NO_PINS: Word = Word { en: "No pinned messages yet.", tr: "Henüz sabitlenmiş mesaj yok." };
pub const CHAT_BACK_TO_LATEST: Word = Word { en: "Back to latest messages", tr: "En yeni mesajlara dön" };
pub const CHAT_CONTEXT_ERROR: Word = Word { en: "This message could not be opened. It may have been deleted.", tr: "Bu mesaj açılamadı. Silinmiş olabilir." };
pub const CHAT_PINNED: Word = Word { en: "Pinned", tr: "Sabitlenmiş" };
pub const CHAT_WELCOME_NOTICE: Word = Word { en: "Welcome {nickname}. Say hi!", tr: "Hoş geldin {nickname}. Merhaba de!" };
pub const CHAT_WELCOME_QUOTE: Word = Word { en: "joined the server", tr: "sunucuya katıldı" };
pub const CHAT_WELCOME_WAVE: Word = Word { en: "Wave to say hi!", tr: "Merhaba demek için el salla!" };
pub const CHAT_WELCOME_WAVE_LABEL: Word = Word { en: "Wave at {nickname}", tr: "{nickname} kişisine el salla" };
pub const CHAT_WELCOME_WAVE_FAILED: Word = Word { en: "The wave could not be sent. Try again.", tr: "El sallama gönderilemedi. Tekrar dene." };
pub const CHAT_MENTIONED: Word = Word { en: "This message mentions you", tr: "Bu mesaj seni etiketliyor" };
pub const SERVER_MENTIONS: Word = Word { en: "{server}, {count} mentions", tr: "{server}, {count} etiket" };
pub const SERVER_MENTION: Word = Word { en: "{server}, 1 mention", tr: "{server}, 1 etiket" };
pub const SERVER_UNREAD_MESSAGES: Word = Word { en: "{server}, unread messages", tr: "{server}, okunmamış mesajlar" };
pub const CHANNEL_MENTIONS: Word = Word { en: "{count} mentions", tr: "{count} etiket" };
pub const CHANNEL_MENTION: Word = Word { en: "1 mention", tr: "1 etiket" };
pub const CHANNEL_UNREAD: Word = Word { en: "unread messages", tr: "okunmamış mesajlar" };
pub const CHANNEL_SETTINGS: Word = Word { en: "Edit channel", tr: "Kanalı düzenle" };
pub const CHANNEL_SETTINGS_FOR: Word = Word { en: "Edit {channel}", tr: "{channel} kanalını düzenle" };
pub const NOTIFY_MUTE_CHANNEL: Word = Word { en: "Mute channel", tr: "Kanalı sessize al" };
pub const NOTIFY_UNMUTE_CHANNEL: Word = Word { en: "Unmute channel", tr: "Kanalın sesini aç" };
pub const NOTIFY_MUTE_CHANNEL_FOR: Word = Word { en: "Mute {channel}", tr: "{channel} kanalını sessize al" };
pub const NOTIFY_UNMUTE_CHANNEL_FOR: Word = Word { en: "Unmute {channel}", tr: "{channel} kanalının sesini aç" };
pub const NOTIFY_MARK_READ: Word = Word { en: "Mark as read", tr: "Okundu olarak işaretle" };
pub const NOTIFY_CHANNEL_OPTIONS: Word = Word { en: "Channel options", tr: "Kanal seçenekleri" };
pub const NOTIFY_CHANNEL_OPTIONS_FOR: Word = Word { en: "Options for {channel}", tr: "{channel} seçenekleri" };
pub const NOTIFY_SETTINGS: Word = Word { en: "Notification settings", tr: "Bildirim ayarları" };
pub const NOTIFY_CURRENT: Word = Word { en: "{label} (current)", tr: "{label} (geçerli)" };
pub const NOTIFY_LEVEL_SERVER: Word = Word { en: "Use server default", tr: "Sunucu varsayılanını kullan" };
pub const NOTIFY_LEVEL_ALL: Word = Word { en: "All messages", tr: "Tüm mesajlar" };
pub const NOTIFY_LEVEL_MENTIONS: Word = Word { en: "Only mentions", tr: "Yalnızca etiketler" };
pub const NOTIFY_LEVEL_NOTHING: Word = Word { en: "Nothing", tr: "Hiçbiri" };
pub const CHAT_NEW_MESSAGES_SINCE: Word = Word { en: "{count} new messages since {time}", tr: "{time} saatinden beri {count} yeni mesaj" };
pub const CHAT_NEW_MESSAGE_SINCE: Word = Word { en: "1 new message since {time}", tr: "{time} saatinden beri 1 yeni mesaj" };
pub const CHAT_NEW_MESSAGES_COUNT: Word = Word { en: "{count} new messages", tr: "{count} yeni mesaj" };
pub const CHAT_NEW_MESSAGES_JUMP: Word = Word { en: "Jump to the first new message", tr: "İlk yeni mesaja git" };
pub const CHAT_NEW_DIVIDER: Word = Word { en: "New", tr: "Yeni" };
pub const CHAT_NEW_DIVIDER_LABEL: Word = Word { en: "New messages from {date}", tr: "{date} tarihinden yeni mesajlar" };
pub const CHAT_MEMBERS_MATCHING: Word = Word { en: "Members matching @{query}", tr: "@{query} ile eşleşen üyeler" };
pub const CHAT_MEMBERS_HEADING: Word = Word { en: "Members", tr: "Üyeler" };
pub const CHAT_MENTION_SUGGESTIONS: Word = Word { en: "Mention suggestions", tr: "Etiket önerileri" };
pub const CHAT_ROLES_HEADING: Word = Word { en: "Roles", tr: "Roller" };
pub const CHAT_COLLECTIVE_HEADING: Word = Word { en: "Everyone and online", tr: "Herkes ve çevrimiçi olanlar" };
pub const CHAT_ROLE_HELP: Word = Word { en: "Notify members with this role who can see this channel.", tr: "Bu kanalı görebilen ve bu role sahip üyeleri bilgilendir." };
pub const CHAT_DELETED_ROLE: Word = Word { en: "deleted role", tr: "silinmiş rol" };
pub const ROLES_MENTIONABLE: Word = Word { en: "Allow anyone to @mention this role", tr: "Herkesin bu rolü @etiketlemesine izin ver" };
pub const ROLES_MENTIONABLE_HELP: Word = Word { en: "Members with Manage roles can always mention every role.", tr: "Rolleri yönet iznine sahip üyeler her rolü her zaman etiketleyebilir." };
pub const AUDIT_CHANGE_MENTIONABLE: Word = Word { en: "Who may mention it changed", tr: "Kimin etiketleyebileceği değişti" };
pub const SERVER_VOICE_SELF: Word = Word { en: "you are in voice", tr: "sesli kanaldasın" };
pub const SERVER_VOICE_OCCUPIED: Word = Word { en: "people in voice", tr: "sesli kanalda kişiler var" };
pub const SERVER_NOTIFICATION_MENU: Word = Word { en: "Message notifications for {server}", tr: "{server} mesaj bildirimleri" };
pub const SERVER_MUTE_NOTIFICATIONS: Word = Word { en: "Mute message notifications", tr: "Mesaj bildirimlerini sessize al" };
pub const SERVER_UNMUTE_NOTIFICATIONS: Word = Word { en: "Unmute message notifications", tr: "Mesaj bildirimlerini aç" };
pub const SERVER_MUTE15M: Word = Word { en: "For 15 minutes", tr: "15 dakika boyunca" };
pub const SERVER_MUTE1H: Word = Word { en: "For 1 hour", tr: "1 saat boyunca" };
pub const SERVER_MUTE3H: Word = Word { en: "For 3 hours", tr: "3 saat boyunca" };
pub const SERVER_MUTE8H: Word = Word { en: "For 8 hours", tr: "8 saat boyunca" };
pub const SERVER_MUTE24H: Word = Word { en: "For 24 hours", tr: "24 saat boyunca" };
pub const SERVER_MUTE_INDEFINITE: Word = Word { en: "Until I turn them back on", tr: "Ben tekrar açana kadar" };
pub const SERVER_NOTIFICATION_SAVE_FAILED: Word = Word { en: "Notification settings could not be saved. Try again.", tr: "Bildirim ayarları kaydedilemedi. Tekrar deneyin." };
pub const SERVER_NOTIFICATION_LOAD_FAILED: Word = Word { en: "Unread state could not be refreshed. Retrying.", tr: "Okunmamış mesaj durumu yenilenemedi. Tekrar deneniyor." };
pub const VOICE_SCREEN_CONNECTION_WARNING: Word = Word { en: "Connection loss or delay is limiting this stream. Quality will recover automatically when the connection improves.", tr: "Bağlantı kaybı veya gecikme bu yayını sınırlıyor. Bağlantı iyileştiğinde kalite otomatik olarak düzelecek." };
pub const SERVER_CURRENT: Word = Word { en: "Current server: {server}", tr: "Mevcut sunucu: {server}" };
pub const SERVER_CURRENT_COPY: Word = Word { en: "These settings apply to the selected server.", tr: "Bu ayarlar seçili sunucuya uygulanır." };
pub const SERVER_CREATE_NEW: Word = Word { en: "Create a new server", tr: "Yeni sunucu oluştur" };
pub const SERVER_CREATE_COPY: Word = Word { en: "Start a separate server with its own channels and members.", tr: "Kendi kanalları ve üyeleri olan ayrı bir sunucu oluşturun." };
pub const CHANNEL_NAME: Word = Word { en: "Channel name", tr: "Kanal adı" };
pub const CHANNEL_RENAME: Word = Word { en: "Rename channel", tr: "Kanalı yeniden adlandır" };
pub const VOICE_NOTICE_CHANNEL_ACCESS_REVOKED: Word = Word { en: "You no longer have access to that voice channel.", tr: "Bu ses kanalına artık erişimin yok." };
pub const CHANNEL_PRIVATE: Word = Word { en: "Private channel", tr: "Özel kanal" };
pub const CHANNEL_NO_ACCESS_VOICE: Word = Word { en: "You don't have access to join this channel.", tr: "Bu kanala katılma erişimin yok." };
pub const CHANNEL_READ_ONLY: Word = Word { en: "You can read this channel, but only members with access can write here.", tr: "Bu kanalı okuyabilirsin, ancak yalnızca erişimi olan üyeler yazabilir." };
pub const CHANNEL_ACCESS: Word = Word { en: "Channel access", tr: "Kanal erişimi" };
pub const CHANNEL_ACCESS_TITLE: Word = Word { en: "Access to {channel}", tr: "{channel} erişimi" };
pub const CHANNEL_ACCESS_PRIVATE: Word = Word { en: "Private channel", tr: "Özel kanal" };
pub const CHANNEL_ACCESS_PRIVATE_HINT: Word = Word { en: "Only owners, Administrator holders, and the members and roles you choose can write here or join.", tr: "Yalnızca sahipler, Yönetici izni olanlar ve seçtiğin üyeler ile roller burada yazabilir veya katılabilir." };
pub const CHANNEL_ACCESS_ROLES: Word = Word { en: "Roles", tr: "Roller" };
pub const CHANNEL_ACCESS_ADMINISTRATOR_ALWAYS: Word = Word { en: "Administrator, always has access", tr: "Yönetici, her zaman erişebilir" };
pub const CHANNEL_ACCESS_VISIBILITY: Word = Word { en: "Who else sees it", tr: "Başka kimler görür" };
pub const CHANNEL_ACCESS_HIDDEN: Word = Word { en: "Hidden from everyone else", tr: "Diğer herkesten gizli" };
pub const CHANNEL_ACCESS_LISTED: Word = Word { en: "Visible to everyone, view only", tr: "Herkese görünür, yalnızca görüntüleme" };
pub const CHANNEL_ACCESS_LISTED_HINT: Word = Word { en: "Others can read it or see who is inside, but not write or join.", tr: "Diğerleri okuyabilir veya içeride kimin olduğunu görebilir, ancak yazamaz ve katılamaz." };
pub const CHANNEL_ACCESS_HIDDEN_HINT: Word = Word { en: "Only people with access see it in the channel list.", tr: "Kanal listesinde yalnızca erişimi olanlar görür." };
pub const CHANNEL_ACCESS_SELECTED: Word = Word { en: "{count} chosen", tr: "{count} seçili" };
pub const CHANNEL_ACCESS_MEMBERS: Word = Word { en: "Members with access", tr: "Erişimi olan üyeler" };
pub const CHANNEL_ACCESS_SEARCH: Word = Word { en: "Search members", tr: "Üye ara" };
pub const CHANNEL_ACCESS_OWNER_ALWAYS: Word = Word { en: "Owner, always has access", tr: "Sahip, her zaman erişimi var" };
pub const CHANNEL_ACCESS_NO_MEMBERS: Word = Word { en: "No members match.", tr: "Eşleşen üye yok." };
pub const CHANNEL_ACCESS_AFK_LOCKED: Word = Word { en: "The AFK channel can't be private.", tr: "AFK kanalı özel olamaz." };
pub const CHANNEL_ACCESS_WELCOME_LOCKED: Word = Word { en: "The Welcome notice channel can't be private.", tr: "Hoş geldin bildirimi kanalı özel olamaz." };
pub const CHANNEL_ACCESS_SAVE: Word = Word { en: "Save access", tr: "Erişimi kaydet" };
pub const CHANNEL_ACCESS_FAILED: Word = Word { en: "Couldn't save channel access. Try again.", tr: "Kanal erişimi kaydedilemedi. Tekrar dene." };
pub const CHANNEL_NAME_LENGTH: Word = Word { en: "Use 2–64 characters.", tr: "2–64 karakter kullanın." };
pub const CHANNEL_RENAME_FAILED: Word = Word { en: "Channel could not be renamed. Try again.", tr: "Kanal yeniden adlandırılamadı. Yeniden deneyin." };
pub const VOICE_HIDE_PEOPLE: Word = Word { en: "Hide people", tr: "Kişileri gizle" };
pub const VOICE_SHOW_PEOPLE: Word = Word { en: "Show people", tr: "Kişileri göster" };
pub const VOICE_MICROPHONE_AND_HEADSET: Word = Word { en: "Microphone and headset", tr: "Mikrofon ve kulaklık" };
pub const VOICE_CALL_CONTROLS: Word = Word { en: "Call controls", tr: "Görüşme kontrolleri" };
pub const VOICE_STREAM_QUALITY: Word = Word { en: "Stream quality: {height}p", tr: "Yayın kalitesi: {height}p" };
pub const AUDIO_CAPTURE_FAULT: Word = Word { en: "Your microphone is not providing audio. Check your audio settings.", tr: "Mikrofonunuz ses sağlamıyor. Ses ayarlarınızı kontrol edin." };
pub const AUDIO_OPEN_SETTINGS: Word = Word { en: "Open audio settings", tr: "Ses ayarlarını aç" };
pub const COMMON_RETRY: Word = Word { en: "Retry", tr: "Yeniden dene" };
pub const SETTINGS_DESKTOP: Word = Word { en: "Desktop", tr: "Masaüstü" };
pub const SETTINGS_SHORTCUTS: Word = Word { en: "Shortcuts", tr: "Kısayollar" };
pub const DESKTOP_SETTINGS_QUIT_ON_CLOSE: Word = Word { en: "Quit Voxly when closing the window", tr: "Pencereyi kapatınca Voxly’den çık" };
pub const DESKTOP_SETTINGS_QUIT_ON_CLOSE_HINT: Word = Word { en: "Off: closing keeps Voxly running in the tray. On: closing quits Voxly and disconnects active calls, with confirmation when needed.", tr: "Kapalı: pencereyi kapatınca Voxly sistem tepsisinde çalışır. Açık: gerektiğinde onay isteyerek Voxly’den çıkar ve etkin aramaları sonlandırır." };
pub const DESKTOP_SETTINGS_UPDATE_REQUIRED: Word = Word { en: "Update the desktop app to change this setting.", tr: "Bu ayarı değiştirmek için masaüstü uygulamasını güncelleyin." };
pub const DESKTOP_SETTINGS_RESET: Word = Word { en: "Reset shortcut", tr: "Kısayolu sıfırla" };
pub const DESKTOP_SETTINGS_EDIT_KEYBIND: Word = Word { en: "Edit keybind", tr: "Kısayolu düzenle" };
pub const DESKTOP_SETTINGS_STOP_RECORDING: Word = Word { en: "Stop recording", tr: "Kaydı durdur" };
pub const DESKTOP_SETTINGS_RECORDING_HINT: Word = Word { en: "Press a shortcut, then stop to save. Esc cancels.", tr: "Kısayola bas, ardından durdurarak kaydet. Esc iptal eder." };
pub const DESKTOP_SETTINGS_RECORDING_EXPIRED: Word = Word { en: "Time's up. Stop saves the shortcut you pressed; Esc cancels.", tr: "Süre doldu. Durdur bastığın kısayolu kaydeder; Esc iptal eder." };
pub const DESKTOP_SETTINGS_RECORDING_EXPIRED_RETRY: Word = Word { en: "Time's up. Select Stop recording, then Edit keybind to try again.", tr: "Süre doldu. Yeniden denemek için önce Kaydı durdur’u, ardından Kısayolu düzenle’yi seçin." };
pub const DESKTOP_SETTINGS_LOCAL: Word = Word { en: "Saved on this computer.", tr: "Bu bilgisayarda kaydedilir." };
pub const DESKTOP_SETTINGS_DEFAULT: Word = Word { en: "Default installation", tr: "Varsayılan kurulum" };
pub const DESKTOP_SETTINGS_NONE: Word = Word { en: "None", tr: "Yok" };
pub const DESKTOP_SETTINGS_STARTUP: Word = Word { en: "Always open the default installation", tr: "Her zaman varsayılan kurulumu aç" };
pub const DESKTOP_SETTINGS_HOME: Word = Word { en: "Home", tr: "Ana sayfa" };
pub const DESKTOP_SETTINGS_FAILED: Word = Word { en: "Could not save desktop settings. Try again.", tr: "Masaüstü ayarları kaydedilemedi. Yeniden deneyin." };
pub const DESKTOP_SETTINGS_PENDING: Word = Word { en: "Confirm the change in the Voxly window to save this shortcut.", tr: "Bu kısayolu kaydetmek için değişikliği Voxly penceresinde onaylayın." };
pub const DESKTOP_SETTINGS_DUPLICATE_OF: Word = Word { en: "{shortcut} is already used by “{action}”, so it can’t be saved here. Choose a different shortcut.", tr: "{shortcut} zaten “{action}” için kullanılıyor, bu yüzden buraya kaydedilemez. Farklı bir kısayol seçin." };
pub const DESKTOP_SETTINGS_DUPLICATE: Word = Word { en: "Each action needs a different shortcut. Your previous binding is retained.", tr: "Her işlev farklı bir kısayol gerektirir. Önceki birleşiminiz korundu." };
pub const DESKTOP_SETTINGS_REQUIRED: Word = Word { en: "This microphone mode needs a shortcut. Switch to Open mic in Audio before clearing or resetting it.", tr: "Bu mikrofon modu için kısayol gerekli. Silmeden veya sıfırlamadan önce Ses bölümünde Açık mikrofonu seçin." };
pub const DESKTOP_SETTINGS_CONFLICT: Word = Word { en: "Shortcut unavailable. Another application may be using it; choose a different binding.", tr: "Kısayol kullanılamıyor. Başka bir uygulama kullanıyor olabilir; farklı bir birleşim seçin." };
pub const DESKTOP_SETTINGS_UNOBSERVED: Word = Word { en: "Voxly did not see those keys pressed. Select Edit keybind, press the shortcut with this window in front, then select Stop recording.", tr: "Voxly bu tuşlara basıldığını görmedi. Kısayolu düzenle’yi seçin, bu pencere öndeyken kısayola basın, ardından Kaydı durdur’u seçin." };
pub const DESKTOP_SETTINGS_MICROPHONE: Word = Word { en: "Desktop microphone", tr: "Masaüstü mikrofonu" };
pub const DESKTOP_SETTINGS_MODE_HINT: Word = Word { en: "Choose how your microphone works. Assign held shortcuts in Shortcuts.", tr: "Mikrofonunuzun nasıl çalışacağını seçin. Basılı tutulan kısayolları Kısayollar bölümünden atayın." };
pub const DESKTOP_SETTINGS_MODE: Word = Word { en: "Microphone mode", tr: "Mikrofon modu" };
pub const DESKTOP_SETTINGS_OPEN_MIC: Word = Word { en: "Open mic", tr: "Açık mikrofon" };
pub const DESKTOP_SETTINGS_PUSH_TO_TALK: Word = Word { en: "Push to talk", tr: "Bas konuş" };
pub const DESKTOP_SETTINGS_PUSH_TO_MUTE: Word = Word { en: "Push to mute", tr: "Bas sustur" };
pub const DESKTOP_SETTINGS_DELAY_ENABLED: Word = Word { en: "Enable push-to-talk release delay", tr: "Bas konuş bırakma gecikmesini etkinleştir" };
pub const DESKTOP_SETTINGS_DELAY: Word = Word { en: "Release delay", tr: "Bırakma gecikmesi" };
pub const DESKTOP_SETTINGS_EDIT_SHORTCUTS: Word = Word { en: "Edit shortcuts", tr: "Kısayolları düzenle" };
pub const DESKTOP_SETTINGS_EDIT_AUDIO: Word = Word { en: "Open audio settings", tr: "Ses ayarlarını aç" };
pub const DESKTOP_SETTINGS_MUTE: Word = Word { en: "Mute / unmute microphone", tr: "Mikrofonu sustur / aç" };
pub const DESKTOP_SETTINGS_DEAFEN: Word = Word { en: "Deafen / undeafen", tr: "Sağırlaştır / geri aç" };
pub const DESKTOP_SETTINGS_PRESS: Word = Word { en: "Press a shortcut…", tr: "Bir kısayola basın…" };
pub const DESKTOP_SETTINGS_RECORD: Word = Word { en: "Record shortcut", tr: "Kısayol kaydet" };
pub const DESKTOP_SETTINGS_SAVE: Word = Word { en: "Save shortcut", tr: "Kısayolu kaydet" };
pub const DESKTOP_SETTINGS_CLEAR: Word = Word { en: "Clear shortcut", tr: "Kısayolu temizle" };
pub const DESKTOP_SETTINGS_INVALID: Word = Word { en: "Use a supported key or combination. Escape and Tab are reserved for recording controls.", tr: "Desteklenen bir tuş veya birleşim kullanın. Escape ve Tab kayıt denetimleri için ayrılmıştır." };
pub const DESKTOP_SETTINGS_DRAFT: Word = Word { en: "Combination recorded. Save to activate it.", tr: "Birleşim kaydedildi. Etkinleştirmek için kaydedin." };
pub const DESKTOP_SETTINGS_ACTIVE: Word = Word { en: "Shortcut active", tr: "Kısayol etkin" };
pub const DESKTOP_SETTINGS_SHORTCUT_HINT: Word = Word { en: "Use left/right modifiers, letters, numbers, punctuation, navigation, numpad, F1–F24, or Mouse 3/4/5, alone or in combinations. Global shortcuts also activate while typing in another app.", tr: "Sol/sağ değiştirici, harf, sayı, noktalama, gezinme, sayısal tuş takımı, F1–F24 veya Fare 3/4/5 tuşlarını tek başına ya da birleşim halinde kullanın. Genel kısayollar başka bir uygulamada yazarken de etkinleşir." };
pub const DESKTOP_OPEN: Word = Word { en: "Open in desktop", tr: "Masaüstünde aç" };
pub const DESKTOP_DOWNLOAD: Word = Word { en: "Download desktop", tr: "Masaüstü uygulamasını indir" };
pub const DESKTOP_OPEN_IN_APP: Word = Word { en: "Open in app", tr: "Uygulamada aç" };
pub const DESKTOP_APP: Word = Word { en: "Desktop app", tr: "Masaüstü uygulaması" };
pub const DESKTOP_APP_HINT: Word = Word { en: "Continue in the Voxly app for Windows. You approve the first sign-in here.", tr: "Voxly’nin Windows uygulamasında devam et. İlk girişi buradan onaylarsın." };
pub const DESKTOP_PREPARE_FAILED: Word = Word { en: "Could not get ready to open the app. Try again.", tr: "Uygulamayı açmak için hazırlık yapılamadı. Tekrar dene." };
pub const DESKTOP_UPDATE_AVAILABLE: Word = Word { en: "Update available", tr: "Güncelleme mevcut" };
pub const DESKTOP_UPDATE_DOWNLOADING: Word = Word { en: "Downloading update", tr: "Güncelleme indiriliyor" };
pub const DESKTOP_UPDATE_READY: Word = Word { en: "Update ready", tr: "Güncelleme hazır" };
pub const DESKTOP_UPDATE_INSTALLING: Word = Word { en: "Restarting to update", tr: "Güncelleme için yeniden başlatılıyor" };
pub const DESKTOP_UPDATE_ERROR: Word = Word { en: "Update unavailable · will retry", tr: "Güncelleme alınamadı · tekrar denenecek" };
pub const DESKTOP_UPDATE_INVALID: Word = Word { en: "Update could not be verified", tr: "Güncelleme doğrulanamadı" };
pub const DESKTOP_UPDATE_REVIEW_ERROR: Word = Word { en: "Could not open update · try again", tr: "Güncelleme ekranı açılamadı · tekrar dene" };
pub const DESKTOP_UPDATE_MANAGE: Word = Word { en: "View desktop updates", tr: "Masaüstü güncellemelerini görüntüle" };
pub const SETTINGS_GENERAL: Word = Word { en: "General", tr: "Genel" };
pub const SETTINGS_NOTIFICATIONS: Word = Word { en: "Notifications", tr: "Bildirimler" };
pub const SETTINGS_ABOUT: Word = Word { en: "About", tr: "Hakkında" };
pub const SETTINGS_DESKTOP_VERSION: Word = Word { en: "Desktop app version", tr: "Masaüstü uygulama sürümü" };
pub const SETTINGS_WEB_VERSION: Word = Word { en: "Web interface version", tr: "Web arayüzü sürümü" };
pub const SETTINGS_INTERFACE: Word = Word { en: "Interface", tr: "Arayüz" };
pub const DESKTOP_OPEN_HINT: Word = Word { en: "Requires the installed Voxly desktop app. First sign-in needs browser approval.", tr: "Kurulu Voxly masaüstü uygulaması gerekir. İlk giriş için tarayıcı onayı gerekir." };
pub const CLIENT_UPDATE_READY: Word = Word { en: "A Voxly update is ready.", tr: "Bir Voxly güncellemesi hazır." };
pub const CLIENT_UPDATE_AFTER_CALL: Word = Word { en: "A Voxly update is ready. End your call and media checks before reloading.", tr: "Bir Voxly güncellemesi hazır. Yeniden yüklemeden önce aramanızı ve medya kontrollerini sonlandırın." };
pub const CLIENT_UPDATE_RELOAD: Word = Word { en: "Reload to update", tr: "Güncellemek için yeniden yükle" };
pub const COMMON_ACTIONS: Word = Word { en: "Actions", tr: "İşlemler" };
pub const COMMON_ACTIVE: Word = Word { en: "Active", tr: "Aktif" };
pub const COMMON_APPEARANCE: Word = Word { en: "Appearance", tr: "Görünüm" };
pub const COMMON_AUTO: Word = Word { en: "Auto", tr: "Otomatik" };
pub const COMMON_BACK_TO_CHAT: Word = Word { en: "Back to chat", tr: "Sohbete dön" };
pub const COMMON_BAN: Word = Word { en: "Ban", tr: "Yasakla" };
pub const COMMON_BANNED: Word = Word { en: "Banned", tr: "Yasaklı" };
pub const COMMON_BOT: Word = Word { en: "Bot", tr: "Bot" };
pub const COMMON_CAMERA: Word = Word { en: "Camera", tr: "Kamera" };
pub const COMMON_CAMERA_OFF: Word = Word { en: "Cam off", tr: "Kamera kapalı" };
pub const COMMON_CHECKING: Word = Word { en: "Checking", tr: "Kontrol ediliyor" };
pub const COMMON_CONNECTED: Word = Word { en: "{count} connected", tr: "{count} bağlı" };
pub const COMMON_COPY: Word = Word { en: "Copy", tr: "Kopyala" };
pub const COMMON_CREATE_INVITE: Word = Word { en: "Create invite", tr: "Davet oluştur" };
pub const COMMON_DARK: Word = Word { en: "Dark", tr: "Koyu" };
pub const COMMON_CANCEL: Word = Word { en: "Cancel", tr: "Vazgeç" };
pub const COMMON_CLOSE: Word = Word { en: "Close", tr: "Kapat" };
pub const COMMON_COPY_FAILED: Word = Word { en: "Could not copy — select the code and copy it by hand.", tr: "Kopyalanamadı — kodu seçip elle kopyala." };
pub const COMMON_DONE: Word = Word { en: "Done", tr: "Tamam" };
pub const SETTINGS_TITLE: Word = Word { en: "Settings", tr: "Ayarlar" };
pub const SETTINGS_ACCOUNT: Word = Word { en: "Account & devices", tr: "Hesap ve cihazlar" };
pub const SETTINGS_AUDIO: Word = Word { en: "Voice & audio", tr: "Ses" };
pub const SETTINGS_APPEARANCE: Word = Word { en: "Appearance", tr: "Görünüm" };
pub const SETTINGS_PRIVACY: Word = Word { en: "Privacy", tr: "Gizlilik" };
pub const SETTINGS_PROFILE: Word = Word { en: "Profile", tr: "Profil" };
pub const SETTINGS_TIME_FORMAT: Word = Word { en: "Time format", tr: "Saat biçimi" };
pub const SETTINGS_TIME_FORMAT12: Word = Word { en: "12-hour", tr: "12 saat" };
pub const SETTINGS_TIME_FORMAT24: Word = Word { en: "24-hour", tr: "24 saat" };
pub const PRIVACY_EXTERNAL_PREVIEWS: Word = Word { en: "External previews", tr: "Dış önizlemeler" };
pub const PRIVACY_EXTERNAL_PREVIEWS_HINT: Word = Word { en: "Enabled providers may receive your IP address and browser information when a preview loads. Turn a provider off to keep its content as a plain link.", tr: "Etkin sağlayıcılar bir önizleme yüklenirken IP adresinizi ve tarayıcı bilgilerinizi alabilir. İçeriği yalnızca bağlantı olarak tutmak için sağlayıcıyı kapatın." };
pub const PRIVACY_ENABLE_ALL: Word = Word { en: "Enable all", tr: "Tümünü etkinleştir" };
pub const PRIVACY_DISABLE_ALL: Word = Word { en: "Disable all", tr: "Tümünü devre dışı bırak" };
pub const ACCOUNT_DELETION_TITLE: Word = Word { en: "Delete account", tr: "Hesabı sil" };
pub const ACCOUNT_DELETION_REQUEST_TITLE: Word = Word { en: "Request permanent deletion", tr: "Kalıcı silme talebi gönder" };
pub const ACCOUNT_DELETION_REQUEST_COPY: Word = Word { en: "Your account stays active until the installation owner approves. The owner will see your server names, effective nicknames, roles and membership states. Approval permanently signs out every device, ends every membership and removes your nicknames while preserving conversation history.", tr: "Kurulum sahibi onaylayana kadar hesabınız etkin kalır. Sahip; sunucu adlarını, etkin takma adlarını, rollerini ve üyelik durumlarını görür. Onay tüm cihazların oturumunu kalıcı olarak kapatır, tüm üyelikleri sonlandırır ve konuşma geçmişini korurken takma adlarınızı kaldırır." };
pub const ACCOUNT_DELETION_CONFIRM_NICKNAME: Word = Word { en: "Type {nickname} to confirm", tr: "Onaylamak için {nickname} yazın" };
pub const ACCOUNT_DELETION_PERMANENT_CONFIRM: Word = Word { en: "I understand this cannot be undone after approval.", tr: "Onaydan sonra bunun geri alınamayacağını anlıyorum." };
pub const ACCOUNT_DELETION_SEND_REQUEST: Word = Word { en: "Send deletion request", tr: "Silme talebini gönder" };
pub const ACCOUNT_DELETION_REQUESTED: Word = Word { en: "Your request was sent to the installation owner.", tr: "Talebiniz kurulum sahibine gönderildi." };
pub const ACCOUNT_DELETION_PENDING_TITLE: Word = Word { en: "Deletion request pending", tr: "Silme talebi bekliyor" };
pub const ACCOUNT_DELETION_PENDING_COPY: Word = Word { en: "You can keep using Voxly or cancel this request until the installation owner approves it.", tr: "Kurulum sahibi onaylayana kadar Voxly'yi kullanmaya devam edebilir veya bu talebi iptal edebilirsiniz." };
pub const ACCOUNT_DELETION_CANCEL_REQUEST: Word = Word { en: "Cancel request", tr: "Talebi iptal et" };
pub const ACCOUNT_DELETION_CANCELLED: Word = Word { en: "The request was cancelled. You can make another request after 24 hours.", tr: "Talep iptal edildi. 24 saat sonra yeniden talep gönderebilirsiniz." };
pub const ACCOUNT_DELETION_CANCELLED_STATE: Word = Word { en: "Your last request was cancelled.", tr: "Son talebiniz iptal edildi." };
pub const ACCOUNT_DELETION_REJECTED: Word = Word { en: "The installation owner rejected your request. You can make another request after 24 hours.", tr: "Kurulum sahibi talebinizi reddetti. 24 saat sonra yeniden talep gönderebilirsiniz." };
pub const ACCOUNT_DELETION_COOLDOWN: Word = Word { en: "Please wait 24 hours after a cancellation or rejection before requesting again.", tr: "İptal veya ret sonrasında yeniden talep göndermek için 24 saat bekleyin." };
pub const ACCOUNT_DELETION_COOLDOWN_REMAINING: Word = Word { en: "You can request again in about {hours} hours.", tr: "Yaklaşık {hours} saat sonra yeniden talep gönderebilirsiniz." };
pub const ACCOUNT_DELETION_LOAD_FAILED: Word = Word { en: "Your deletion request status could not be loaded.", tr: "Silme talebinizin durumu yüklenemedi." };
pub const ACCOUNT_DELETION_REQUEST_FAILED: Word = Word { en: "The deletion request could not be sent.", tr: "Silme talebi gönderilemedi." };
pub const ACCOUNT_DELETION_CANCEL_FAILED: Word = Word { en: "The deletion request could not be cancelled.", tr: "Silme talebi iptal edilemedi." };
pub const OWNER_ACCOUNTS_DELETION_REQUESTS: Word = Word { en: "Deletion requests", tr: "Silme talepleri" };
pub const OWNER_ACCOUNTS_DELETION_REQUESTS_COPY: Word = Word { en: "Review requests before approving deletion.", tr: "Silmeyi onaylamadan önce talepleri incele." };
pub const OWNER_ACCOUNTS_REQUESTED_ON: Word = Word { en: "Requested {date}", tr: "Talep tarihi: {date}" };
pub const OWNER_ACCOUNTS_PENDING_REQUESTS: Word = Word { en: "Pending requests", tr: "Bekleyen talepler" };
pub const OWNER_ACCOUNTS_NO_DELETION_REQUESTS: Word = Word { en: "There are no pending deletion requests.", tr: "Bekleyen silme talebi yok." };
pub const OWNER_ACCOUNTS_APPROVE_DELETION: Word = Word { en: "Approve deletion", tr: "Silmeyi onayla" };
pub const OWNER_ACCOUNTS_REJECT_DELETION: Word = Word { en: "Reject", tr: "Reddet" };
pub const OWNER_ACCOUNTS_APPROVE_TITLE: Word = Word { en: "Permanently delete {nickname}?", tr: "{nickname} kalıcı olarak silinsin mi?" };
pub const OWNER_ACCOUNTS_APPROVE_COPY: Word = Word { en: "This approves the member's request and immediately removes access and personal nicknames. It cannot be undone.", tr: "Bu işlem üyenin talebini onaylar; erişimi ve kişisel takma adları hemen kaldırır. Geri alınamaz." };
pub const OWNER_ACCOUNTS_REJECT_TITLE: Word = Word { en: "Reject {nickname}'s request?", tr: "{nickname} kullanıcısının talebi reddedilsin mi?" };
pub const OWNER_ACCOUNTS_REJECT_COPY: Word = Word { en: "The account stays active. The member may request again after 24 hours.", tr: "Hesap etkin kalır. Üye 24 saat sonra yeniden talep gönderebilir." };
pub const OWNER_ACCOUNTS_BACK: Word = Word { en: "Back to accounts", tr: "Hesaplara dön" };
pub const OWNER_ACCOUNTS_ALL: Word = Word { en: "All accounts", tr: "Tüm hesaplar" };
pub const OWNER_ACCOUNTS_PEOPLE: Word = Word { en: "People", tr: "Kişiler" };
pub const OWNER_ACCOUNTS_BOTS: Word = Word { en: "Bots", tr: "Botlar" };
pub const OWNER_ACCOUNTS_MEMBERSHIPS: Word = Word { en: "Server memberships", tr: "Sunucu üyelikleri" };
pub const OWNER_ACCOUNTS_VIEW: Word = Word { en: "Manage {nickname}", tr: "{nickname} hesabını yönet" };
pub const OWNER_ACCOUNTS_ACCOUNTS: Word = Word { en: "Accounts", tr: "Hesaplar" };
pub const OWNER_ACCOUNTS_ACCOUNTS_COPY: Word = Word { en: "Find an account and review its memberships.", tr: "Bir hesabı bul, üyeliklerini incele." };
pub const OWNER_ACCOUNTS_SEARCH: Word = Word { en: "Search by global nickname", tr: "Genel takma ada göre ara" };
pub const OWNER_ACCOUNTS_SEARCH_ACTION: Word = Word { en: "Search", tr: "Ara" };
pub const OWNER_ACCOUNTS_NO_ACCOUNTS_FOUND: Word = Word { en: "No accounts found.", tr: "Hesap bulunamadı." };
pub const OWNER_ACCOUNTS_SELECT_PROMPT: Word = Word { en: "Select an account to see details.", tr: "Ayrıntılar için bir hesap seç." };
pub const OWNER_ACCOUNTS_ONE_SERVER: Word = Word { en: "1 server", tr: "1 sunucu" };
pub const OWNER_ACCOUNTS_SERVER_COUNT: Word = Word { en: "{count} servers", tr: "{count} sunucu" };
pub const OWNER_ACCOUNTS_DELETED_STATE: Word = Word { en: "Deleted", tr: "Silindi" };
pub const OWNER_ACCOUNTS_DELETE_NOW: Word = Word { en: "Delete account now", tr: "Hesabı şimdi sil" };
pub const OWNER_ACCOUNTS_DELETE_TITLE: Word = Word { en: "Permanently delete {nickname}?", tr: "{nickname} kalıcı olarak silinsin mi?" };
pub const OWNER_ACCOUNTS_DELETE_COPY: Word = Word { en: "This owner-initiated deletion does not require the member's consent. Every device is signed out and the account cannot be recovered.", tr: "Kurulum sahibi tarafından başlatılan bu silme işlemi üyenin onayını gerektirmez. Tüm cihazların oturumu kapatılır ve hesap kurtarılamaz." };
pub const OWNER_ACCOUNTS_PROTECTED: Word = Word { en: "Installation owners, Bots, deleted accounts and accounts that own a server cannot be deleted.", tr: "Kurulum sahipleri, Botlar, silinmiş hesaplar ve bir sunucunun sahibi olan hesaplar silinemez." };
pub const OWNER_ACCOUNTS_DELETED: Word = Word { en: "The account was permanently deleted.", tr: "Hesap kalıcı olarak silindi." };
pub const OWNER_ACCOUNTS_LOAD_FAILED: Word = Word { en: "Account data could not be loaded.", tr: "Hesap verileri yüklenemedi." };
pub const OWNER_ACCOUNTS_ACTION_FAILED: Word = Word { en: "The account action could not be completed.", tr: "Hesap işlemi tamamlanamadı." };
pub const ACCOUNT_LIFECYCLE_MEMBERSHIP_ACTIVE: Word = Word { en: "active", tr: "etkin" };
pub const ACCOUNT_LIFECYCLE_MEMBERSHIP_BANNED: Word = Word { en: "banned", tr: "yasaklı" };
pub const ACCOUNT_LIFECYCLE_MEMBERSHIP_REMOVED: Word = Word { en: "removed", tr: "çıkarılmış" };
pub const SETTINGS_OPEN: Word = Word { en: "Settings", tr: "Ayarlar" };
pub const NOTIFICATION_VOICE_ERROR_TITLE: Word = Word { en: "Voice problem", tr: "Ses sorunu" };
pub const NOTIFICATION_VOICE_NOTICE_TITLE: Word = Word { en: "Voice update", tr: "Ses güncellemesi" };
pub const NOTIFICATION_ACCOUNT_DELETION_REQUEST_TITLE: Word = Word { en: "Account deletion requested", tr: "Hesap silme talebi" };
pub const NOTIFICATION_ACCOUNT_DELETION_REQUEST_COPY: Word = Word { en: "A member is waiting for the installation owner's decision.", tr: "Bir üye kurulum sahibinin kararını bekliyor." };
pub const NOTIFICATION_SETTINGS_ERROR_TITLE: Word = Word { en: "This setting could not be completed", tr: "Bu ayar tamamlanamadı" };
pub const NOTIFICATION_DISMISS: Word = Word { en: "Dismiss notification", tr: "Bildirimi kapat" };
pub const NOTIFICATION_OCCURRENCES: Word = Word { en: "Repeated {count} times", tr: "{count} kez tekrarlandı" };
pub const NOTIFICATION_REGION: Word = Word { en: "Notifications", tr: "Bildirimler" };
pub const COMMON_DELETE: Word = Word { en: "Delete", tr: "Sil" };
pub const COMMON_DELETED_MEMBER: Word = Word { en: "Deleted member", tr: "Silinmiş üye" };
pub const COMMON_DELETE_FAILED: Word = Word { en: "Deletion could not be completed.", tr: "Silme işlemi tamamlanamadı." };
pub const COMMON_DEAFEN: Word = Word { en: "Deafen", tr: "Sesi kapat" };
pub const COMMON_DEAFENED: Word = Word { en: "Deafened", tr: "Sağırlaştırıldı" };
pub const COMMON_END: Word = Word { en: "End", tr: "Bitir" };
pub const COMMON_EDIT: Word = Word { en: "Edit", tr: "Düzenle" };
pub const COMMON_EXPIRY: Word = Word { en: "Expiry", tr: "Süre" };
pub const COMMON_FULLSCREEN: Word = Word { en: "Fullscreen", tr: "Tam ekran" };
pub const COMMON_INVITE: Word = Word { en: "Invite", tr: "Davet" };
pub const COMMON_LANGUAGE: Word = Word { en: "Language", tr: "Dil" };
pub const COMMON_LEAVE: Word = Word { en: "Leave", tr: "Ayrıl" };
pub const COMMON_LIGHT: Word = Word { en: "Light", tr: "Açık" };
pub const COMMON_LOADING: Word = Word { en: "Loading", tr: "Yükleniyor" };
pub const COMMON_LIVE: Word = Word { en: "LIVE", tr: "CANLI" };
pub const COMMON_LOGOUT: Word = Word { en: "Log Out", tr: "Çıkış" };
pub const COMMON_MEMBER: Word = Word { en: "Member", tr: "Üye" };
pub const COMMON_MEMBERS: Word = Word { en: "Members", tr: "Üyeler" };
pub const COMMON_MESSAGE: Word = Word { en: "Message", tr: "Mesaj" };
pub const COMMON_MIC: Word = Word { en: "Mic", tr: "Mikrofon" };
pub const COMMON_MUTE_MIC: Word = Word { en: "Mute mic", tr: "Mikrofonu kapat" };
pub const COMMON_MUTED: Word = Word { en: "Muted", tr: "Sessiz" };
pub const COMMON_NO_EXPIRY: Word = Word { en: "no expiry", tr: "süresiz" };
pub const COMMON_OFFLINE: Word = Word { en: "Offline", tr: "Çevrimdışı" };
pub const COMMON_ONLINE: Word = Word { en: "Online", tr: "Çevrimiçi" };
pub const COMMON_OWNER: Word = Word { en: "Owner", tr: "Owner" };
pub const COMMON_PRIVATE_ROOM: Word = Word { en: "Private room", tr: "Özel oda" };
pub const COMMON_REVOKE: Word = Word { en: "Revoke", tr: "İptal et" };
pub const COMMON_ROLE: Word = Word { en: "Role", tr: "Rol" };
pub const COMMON_ROOMS: Word = Word { en: "Rooms", tr: "Odalar" };
pub const COMMON_SEND: Word = Word { en: "Send", tr: "Gönder" };
pub const COMMON_SENDING: Word = Word { en: "Sending", tr: "Gönderiliyor" };
pub const COMMON_SAVE: Word = Word { en: "Save", tr: "Kaydet" };
pub const COMMON_SESSION: Word = Word { en: "Session", tr: "Oturum" };
pub const COMMON_SESSIONS: Word = Word { en: "Sessions", tr: "Oturumlar" };
pub const COMMON_SHARE: Word = Word { en: "Share", tr: "Paylaş" };
pub const COMMON_SHARE_OFF: Word = Word { en: "Share off", tr: "Paylaşım kapalı" };
pub const COMMON_START_CAMERA: Word = Word { en: "Start camera", tr: "Kamerayı aç" };
pub const COMMON_START_SCREEN_SHARE: Word = Word { en: "Share screen", tr: "Ekranı paylaş" };
pub const COMMON_STOP_CAMERA: Word = Word { en: "Stop camera", tr: "Kamerayı kapat" };
pub const COMMON_STOP_SCREEN_SHARE: Word = Word { en: "Stop sharing", tr: "Paylaşımı durdur" };
pub const COMMON_UNDEAFEN: Word = Word { en: "Enable sound", tr: "Sesi aç" };
pub const COMMON_UNMUTE_MIC: Word = Word { en: "Unmute mic", tr: "Mikrofonu aç" };
pub const COMMON_STATE: Word = Word { en: "State", tr: "Durum" };
pub const COMMON_STATUS: Word = Word { en: "Status", tr: "Durum" };
pub const COMMON_TYPE_TO_CONFIRM: Word = Word { en: "Type the exact name to confirm", tr: "Onaylamak için adı birebir yaz" };
pub const COMMON_UNBAN: Word = Word { en: "Unban", tr: "Yasağı kaldır" };
pub const COMMON_USER: Word = Word { en: "User", tr: "Kullanıcı" };
pub const COMMON_USERS: Word = Word { en: "Users", tr: "Kullanıcılar" };
pub const BROWSER_STEAM_OVERLAY_LABEL: Word = Word { en: "Unsupported browser", tr: "Desteklenmeyen tarayıcı" };
pub const BROWSER_STEAM_OVERLAY_TITLE: Word = Word { en: "Open Voxly in a regular browser", tr: "Voxly’yi normal bir tarayıcıda aç" };
pub const BROWSER_STEAM_OVERLAY_STATUS: Word = Word { en: "Steam Shift+Tab cannot run voice chat", tr: "Steam Shift+Tab sesli sohbeti çalıştıramaz" };
pub const BROWSER_STEAM_OVERLAY_COPY: Word = Word { en: "Steam's Shift+Tab browser does not provide the microphone access Voxly needs. Copy this page's address and open it in Chrome, Edge, Firefox, or Safari.", tr: "Steam Shift+Tab tarayıcısı Voxly’nin ihtiyaç duyduğu mikrofon iznini vermiyor. Bu sayfanın adresini kopyalayıp Chrome, Edge, Firefox veya Safari’de aç." };
pub const CONNECTION_CONNECTING: Word = Word { en: "Connecting", tr: "Bağlanıyor" };
pub const CONNECTION_CONNECTING_COPY: Word = Word { en: "Opening the realtime room state.", tr: "Canlı oda durumu açılıyor." };
pub const CONNECTION_LIVE: Word = Word { en: "Connected", tr: "Bağlı" };
pub const CONNECTION_LIVE_COPY: Word = Word { en: "Room state is updating live.", tr: "Oda durumu canlı güncelleniyor." };
pub const CONNECTION_OFFLINE: Word = Word { en: "Offline", tr: "Çevrimdışı" };
pub const CONNECTION_OFFLINE_COPY: Word = Word { en: "Room state will resume after reconnect.", tr: "Yeniden bağlanınca oda durumu devam eder." };
pub const CONNECTION_RECONNECTING: Word = Word { en: "Reconnecting", tr: "Yeniden bağlanıyor" };
pub const CONNECTION_RECONNECTING_COPY: Word = Word { en: "Restoring your connection…", tr: "Bağlantınız geri yükleniyor…" };
pub const CONNECTION_BROWSER_OFFLINE: Word = Word { en: "You’re offline. Check your connection.", tr: "Çevrimdışısınız. Bağlantınızı kontrol edin." };
pub const CONNECTION_SERVER_UNREACHABLE: Word = Word { en: "Waiting for the Voxly server…", tr: "Voxly sunucusu bekleniyor…" };
pub const CONNECTION_RETRY_ATTEMPT: Word = Word { en: "Reconnect attempt {count}", tr: "Yeniden bağlanma denemesi {count}" };
pub const DEVICES_LINK_DEVICE: Word = Word { en: "Link a device", tr: "Cihaz bağla" };
pub const LINK_TITLE: Word = Word { en: "Link a device", tr: "Cihaz bağla" };
pub const LINK_GUIDE_COPY: Word = Word { en: "Adding another device takes three steps. The first two happen on the device you are adding.", tr: "Başka bir cihaz eklemek üç adım. İlk ikisi eklediğin cihazda oluyor." };
pub const LINK_STEP1: Word = Word { en: "On the other device, open ", tr: "Diğer cihazda şunu aç: " };
pub const LINK_STEP2: Word = Word { en: "Type the code shown here.", tr: "Burada görünen kodu yaz." };
pub const LINK_STEP3: Word = Word { en: "Come back here and approve it.", tr: "Buraya dönüp onayla." };
pub const LINK_GUIDE_CONTINUE: Word = Word { en: "Show me the code", tr: "Kodu göster" };
pub const LINK_DONT_SHOW_AGAIN: Word = Word { en: "Do not show this again", tr: "Bir daha gösterme" };
pub const LINK_HOW_IT_WORKS: Word = Word { en: "How does this work?", tr: "Bu nasıl çalışıyor?" };
pub const LINK_SCAN_HINT: Word = Word { en: "Scan this with your other device, or type the code below.", tr: "Diğer cihazınla bunu okut, ya da aşağıdaki kodu yaz." };
pub const LINK_NEW_CODE: Word = Word { en: "New code", tr: "Yeni kod" };
pub const LINK_CODE_COPY: Word = Word { en: "On your other device, open voxly and go to Link a device, then enter this code.", tr: "Diğer cihazında voxly’yi aç, Cihaz bağla’ya gir ve bu kodu yaz." };
pub const LINK_EXPIRES_PREFIX: Word = Word { en: "Expires in ", tr: "" };
pub const LINK_EXPIRES_SUFFIX: Word = Word { en: " seconds", tr: " saniye sonra geçersiz" };
pub const LINK_EXPIRED: Word = Word { en: "That code has expired.", tr: "Kodun süresi doldu." };
pub const LINK_MINT_FAILED: Word = Word { en: "A code could not be created.", tr: "Kod oluşturulamadı." };
pub const LINK_ANSWER_FAILED: Word = Word { en: "That answer could not be sent.", tr: "Cevap gönderilemedi." };
pub const LINK_APPROVE_COPY: Word = Word { en: "{device} is asking to sign in as you.", tr: "{device} senin hesabınla girmek istiyor." };
pub const LINK_CONFIRMATION_LABEL: Word = Word { en: "Confirmation number", tr: "Doğrulama numarası" };
pub const LINK_CONFIRMATION_HINT: Word = Word { en: "Approve only if your other device is showing this same number.", tr: "Yalnızca diğer cihazın da aynı numarayı gösteriyorsa onayla." };
pub const LINK_APPROVE: Word = Word { en: "Approve", tr: "Onayla" };
pub const LINK_REFUSE: Word = Word { en: "Refuse", tr: "Reddet" };
pub const LINK_REFUSED: Word = Word { en: "That request was refused.", tr: "İstek reddedildi." };
pub const LINK_LINKED: Word = Word { en: "Your device is linked.", tr: "Cihazın bağlandı." };
pub const LINK_ENTER_TITLE: Word = Word { en: "Link this device", tr: "Bu cihazı bağla" };
pub const LINK_ENTER_COPY: Word = Word { en: "Enter the code shown on a device you are already signed in on.", tr: "Zaten girişli olduğun bir cihazda görünen kodu yaz." };
pub const LINK_CODE_LABEL: Word = Word { en: "Link code", tr: "Bağlama kodu" };
pub const LINK_CODE_INVALID: Word = Word { en: "That code is not valid. Ask for a new one.", tr: "Bu kod geçerli değil. Yeni bir kod iste." };
pub const LINK_CONTINUE: Word = Word { en: "Continue", tr: "Devam" };
pub const LINK_WAITING_TITLE: Word = Word { en: "Waiting for approval", tr: "Onay bekleniyor" };
pub const LINK_WAITING_COPY: Word = Word { en: "Approve this on your other device. Check that it is showing this number.", tr: "Diğer cihazından onayla. Orada da bu numaranın göründüğünü kontrol et." };
pub const LINK_START_OVER: Word = Word { en: "Try another code", tr: "Başka bir kod dene" };
pub const DESKTOP_SIGN_IN_LAUNCH_WAITING: Word = Word { en: "Allow your browser to open Voxly. Then compare the code and approve it here.", tr: "Tarayıcının Voxly’yi açmasına izin ver. Sonra kodu karşılaştırıp burada onayla." };
pub const DESKTOP_SIGN_IN_RETURN_BROWSER: Word = Word { en: "Approve this code in your browser.", tr: "Bu kodu tarayıcında onayla." };
pub const DESKTOP_SIGN_IN_USE_CODE: Word = Word { en: "Use a Link code instead", tr: "Bağlama kodu kullan" };
pub const DESKTOP_SIGN_IN_EXPIRED_BROWSER: Word = Word { en: "This request expired. Open Voxly again to retry.", tr: "İsteğin süresi doldu. Yeniden denemek için Voxly’yi tekrar aç." };
pub const DESKTOP_SIGN_IN_TITLE: Word = Word { en: "Sign in with browser", tr: "Tarayıcıyla giriş yap" };
pub const DESKTOP_SIGN_IN_COPY: Word = Word { en: "Already signed in on this installation in your browser? Start there: your browser opens Voxly here and asks you to approve.", tr: "Bu kurulumda tarayıcında zaten girişli misin? Oradan başlat: tarayıcın Voxly’yi burada açar ve onaylamanı ister." };
pub const DESKTOP_SIGN_IN_START_TITLE: Word = Word { en: "Sign in to the Voxly desktop app", tr: "Voxly masaüstü uygulamasında giriş yap" };
pub const DESKTOP_SIGN_IN_START_COPY: Word = Word { en: "Open Voxly in the desktop app from here, then approve the code it shows. Only start this from your own computer.", tr: "Buradan Voxly’yi masaüstü uygulamasında aç, sonra gösterdiği kodu onayla. Bunu yalnızca kendi bilgisayarından başlat." };
pub const DESKTOP_SIGN_IN_START_SIGNED_OUT: Word = Word { en: "Sign in on this installation in this browser first, then open this page again. Or use a Link code in the desktop app.", tr: "Önce bu tarayıcıda bu kuruluma giriş yap, sonra bu sayfayı yeniden aç. Ya da masaüstü uygulamasında bağlama kodu kullan." };
pub const DESKTOP_SIGN_IN_START: Word = Word { en: "Start browser sign-in", tr: "Tarayıcıyla girişi başlat" };
pub const DESKTOP_SIGN_IN_WAITING: Word = Word { en: "Waiting for browser approval…", tr: "Tarayıcı onayı bekleniyor…" };
pub const DESKTOP_SIGN_IN_REFUSED: Word = Word { en: "The browser refused this request.", tr: "Tarayıcı bu isteği reddetti." };
pub const DESKTOP_SIGN_IN_EXPIRED: Word = Word { en: "This request expired. Start a new one from the desktop window.", tr: "Bu isteğin süresi doldu. Masaüstü penceresinden yeni bir istek başlat." };
pub const DESKTOP_SIGN_IN_FAILED: Word = Word { en: "Browser sign-in could not be completed. Try again or use a Link code.", tr: "Tarayıcıyla giriş tamamlanamadı. Tekrar dene veya bağlama kodu kullan." };
pub const DESKTOP_SIGN_IN_APPROVAL_TITLE: Word = Word { en: "Approve desktop sign-in", tr: "Masaüstü girişini onayla" };
pub const DESKTOP_SIGN_IN_APPROVAL_COPY: Word = Word { en: "{device} is asking to sign in as {account}.", tr: "{device}, {account} hesabıyla giriş yapmak istiyor." };
pub const DESKTOP_SIGN_IN_SIGN_IN_FIRST: Word = Word { en: "Sign in to this installation in your browser first, then reopen the approval address.", tr: "Önce tarayıcında bu kuruluma giriş yap, ardından onay adresini yeniden aç." };
pub const DESKTOP_SIGN_IN_APPROVED: Word = Word { en: "Approved. Voxly will finish signing in automatically.", tr: "Onaylandı. Voxly girişi otomatik tamamlayacak." };
pub const RECOVERY_TITLE: Word = Word { en: "Recover your account", tr: "Hesabını kurtar" };
pub const RECOVERY_ENTER_COPY: Word = Word { en: "Enter the recovery code you saved.", tr: "Kaydettiğin kurtarma kodunu yaz." };
pub const RECOVERY_COST: Word = Word { en: "This signs you out on every other device, and uses up the code — a recovery code works once. If you still have a device signed in, link that instead.", tr: "Bu, diğer bütün cihazlarındaki oturumunu kapatır ve kodu harcar — kurtarma kodu bir kez çalışır. Hâlâ girişli bir cihazın varsa onun yerine cihaz bağla." };
pub const RECOVERY_CODE_LABEL: Word = Word { en: "Recovery code", tr: "Kurtarma kodu" };
pub const RECOVERY_CONTINUE: Word = Word { en: "Recover account", tr: "Hesabı kurtar" };
pub const RECOVERY_INVALID: Word = Word { en: "That recovery code is not valid.", tr: "Bu kurtarma kodu geçerli değil." };
pub const RECOVERY_REVEAL_TITLE: Word = Word { en: "Save your recovery code", tr: "Kurtarma kodunu kaydet" };
pub const RECOVERY_WHERE_TO_USE: Word = Word { en: "When you need it, go to ", tr: "İhtiyacın olduğunda şuraya git: " };
pub const RECOVERY_GUIDE_TITLE: Word = Word { en: "What is a recovery code?", tr: "Kurtarma kodu nedir?" };
pub const RECOVERY_GUIDE_COPY: Word = Word { en: "It is the way back into your account when no device is signed in any more. You were shown one when you joined, and again each time you used one.", tr: "Hiçbir cihazında oturum kalmadığında hesabına dönüş yolun. Katılırken bir tane gösterildi, her kullandığında da yenisi gösterildi." };
pub const RECOVERY_GUIDE_STEP1: Word = Word { en: "Find the code you saved.", tr: "Kaydettiğin kodu bul." };
pub const RECOVERY_GUIDE_STEP2: Word = Word { en: "Enter it below.", tr: "Aşağıya yaz." };
pub const RECOVERY_GUIDE_STEP3: Word = Word { en: "You are signed in here, and every other device is signed out.", tr: "Burada giriş yaparsın, diğer bütün cihazların çıkış yapar." };
pub const RECOVERY_GUIDE_CONTINUE: Word = Word { en: "I have my code", tr: "Kodum var" };
pub const RECOVERY_NO_CODE: Word = Word { en: "If you did not save one, ask the server owner for a new invite link. Your old account cannot be reached without the code.", tr: "Kaydetmediysen sunucu sahibinden yeni bir davet linki iste. Kod olmadan eski hesabına ulaşılamaz." };
pub const RECOVERY_HOW_IT_WORKS: Word = Word { en: "What is this?", tr: "Bu nedir?" };
pub const RECOVERY_REVEAL_COPY: Word = Word { en: "This is the only way back if you lose every signed-in device. It is shown once and cannot be shown again.", tr: "Girişli bütün cihazlarını kaybedersen geri dönmenin tek yolu bu. Bir kez gösterilir, tekrar gösterilemez." };
pub const RECOVERY_COPY: Word = Word { en: "Copy code", tr: "Kodu kopyala" };
pub const RECOVERY_COPIED: Word = Word { en: "Copied", tr: "Kopyalandı" };
pub const RECOVERY_SAVED_CONFIRM: Word = Word { en: "I have saved this code somewhere safe.", tr: "Bu kodu güvenli bir yere kaydettim." };
pub const RECOVERY_SETTINGS_TITLE: Word = Word { en: "Recovery code", tr: "Kurtarma kodu" };
pub const RECOVERY_SETTINGS_HINT: Word = Word { en: "Your way back in if you lose every signed-in device.", tr: "Girişli bütün cihazlarını kaybedersen geri dönüş yolun." };
pub const RECOVERY_MISSING: Word = Word { en: "You do not have a recovery code yet.", tr: "Henüz bir kurtarma kodun yok." };
pub const RECOVERY_PRESENT: Word = Word { en: "You have a recovery code saved.", tr: "Kayıtlı bir kurtarma kodun var." };
pub const RECOVERY_CREATE: Word = Word { en: "Create a recovery code", tr: "Kurtarma kodu oluştur" };
pub const RECOVERY_REGENERATE: Word = Word { en: "Replace recovery code", tr: "Kurtarma kodunu değiştir" };
pub const RECOVERY_REGENERATE_HINT: Word = Word { en: "Replacing it makes your old code stop working, and signs out your other devices.", tr: "Değiştirirsen eski kodun çalışmaz olur ve diğer cihazların çıkış yapar." };
pub const RECOVERY_REGENERATE_WARNING: Word = Word { en: "This makes your old code stop working and signs you out on every other device. This one stays signed in.", tr: "Bu, eski kodunu geçersiz kılar ve diğer bütün cihazlarındaki oturumunu kapatır. Bu cihaz açık kalır." };
pub const RECOVERY_REGENERATE_CONFIRM: Word = Word { en: "Replace it", tr: "Değiştir" };
pub const RECOVERY_OTHERS_SIGNED_OUT: Word = Word { en: "Your other devices have been signed out.", tr: "Diğer cihazlarının oturumu kapatıldı." };
pub const RECOVERY_CREATE_FAILED: Word = Word { en: "A recovery code could not be created.", tr: "Kurtarma kodu oluşturulamadı." };
pub const RECOVERY_LOST_DEVICE: Word = Word { en: "Lost every device? Recover your account", tr: "Bütün cihazlarını mı kaybettin? Hesabını kurtar" };
pub const VOICE_NOTICE_JOINED_ANOTHER_DEVICE: Word = Word { en: "Voice moved to your other device.", tr: "Ses diğer cihazına geçti." };
pub const VOICE_NOTICE_JOINED_ANOTHER_ROOM: Word = Word { en: "You joined another voice channel.", tr: "Başka bir ses kanalına katıldın." };
pub const VOICE_NOTICE_OWNER_DISCONNECT: Word = Word { en: "You were disconnected from voice.", tr: "Sesten çıkarıldın." };
pub const VOICE_NOTICE_ACCESS_REVOKED: Word = Word { en: "Your access to this server ended.", tr: "Bu sunucudaki erişimin sona erdi." };
pub const VOICE_NOTICE_ROOM_GONE: Word = Word { en: "That voice channel is gone.", tr: "O ses kanalı artık yok." };
pub const LANDING_LINK_DEVICE: Word = Word { en: "Add this device to your account", tr: "Bu cihazı hesabına ekle" };
pub const LANDING_RECOVER: Word = Word { en: "Lost every device?", tr: "Bütün cihazlarını mı kaybettin?" };
pub const SESSION_REVOKED: Word = Word { en: "This browser no longer has a valid session. Use another signed-in device, your recovery code, or an access link to sign in again.", tr: "Bu tarayıcının artık geçerli bir oturumu yok. Yeniden giriş yapmak için oturumun açık olduğu başka bir cihazı, kurtarma kodunu veya bir erişim bağlantısını kullan." };
pub const SESSION_ACCOUNT_DELETION_APPROVED: Word = Word { en: "Your account deletion request was approved. The account and its memberships have been permanently deleted.", tr: "Hesap silme talebiniz onaylandı. Hesap ve üyelikleri kalıcı olarak silindi." };
pub const SESSION_ACCOUNT_DELETED_BY_OWNER: Word = Word { en: "The installation owner permanently deleted your account.", tr: "Kurulum sahibi hesabınızı kalıcı olarak sildi." };
pub const SESSION_REUSED: Word = Word { en: "This browser has an older session credential that is no longer accepted. Sign in again and check your devices.", tr: "Bu tarayıcıda artık kabul edilmeyen eski bir oturum bilgisi var. Yeniden giriş yapıp cihazlarını kontrol et." };
pub const DEVICES_ARRIVED_BY_LINK: Word = Word { en: "Added with a link code", tr: "Bağlama koduyla eklendi" };
pub const DEVICES_ARRIVED_BY_RECOVERY: Word = Word { en: "Added with a recovery code", tr: "Kurtarma koduyla eklendi" };
pub const DEVICES_TITLE: Word = Word { en: "Your devices", tr: "Cihazların" };
pub const DEVICES_HINT: Word = Word { en: "Everything signed in as you. Sign out anything you do not recognise.", tr: "Senin hesabınla açık olan her şey. Tanımadığın bir cihaz varsa çıkış yaptır." };
pub const DEVICES_LOADING: Word = Word { en: "Loading your devices", tr: "Cihazların yükleniyor" };
pub const DEVICES_LOAD_FAILED: Word = Word { en: "Your devices could not be loaded.", tr: "Cihazların yüklenemedi." };
pub const DEVICES_SIGN_OUT: Word = Word { en: "Sign out", tr: "Çıkış yaptır" };
pub const DEVICES_SIGN_OUT_TITLE: Word = Word { en: "Sign this device out?", tr: "Bu cihazı çıkarayım mı?" };
pub const DEVICES_SIGN_OUT_COPY: Word = Word { en: "{device} will be signed out straight away. It will have to be linked again to get back in.", tr: "{device} hemen çıkış yapacak. Geri girmek için yeniden bağlanması gerekir." };
pub const DEVICES_SIGN_OUT_FAILED: Word = Word { en: "That device could not be signed out.", tr: "O cihaz çıkarılamadı." };
pub const DEVICES_THIS_DEVICE: Word = Word { en: "This device", tr: "Bu cihaz" };
pub const DEVICES_LAST_USED: Word = Word { en: "Last used {when}", tr: "Son kullanım: {when}" };
pub const DEVICES_TODAY: Word = Word { en: "today", tr: "bugün" };
pub const DEVICES_YESTERDAY: Word = Word { en: "yesterday", tr: "dün" };
pub const DEVICES_DAYS_AGO: Word = Word { en: "{count} days ago", tr: "{count} gün önce" };
pub const DEVICES_WHEN_UNKNOWN: Word = Word { en: "at an unknown time", tr: "bilinmeyen bir zaman" };
pub const VOICE_QUALITY_CONNECTED: Word = Word { en: "Voice connected", tr: "Ses bağlı" };
pub const VOICE_QUALITY_DETAILS: Word = Word { en: "Voice connection", tr: "Ses bağlantısı" };
pub const VOICE_QUALITY_LATENCY: Word = Word { en: "Latency", tr: "Gecikme" };
pub const VOICE_QUALITY_LATENCY_VALUE: Word = Word { en: "{value} ms", tr: "{value} ms" };
pub const VOICE_QUALITY_LOSS: Word = Word { en: "Packet loss", tr: "Paket kaybı" };
pub const VOICE_QUALITY_LOSS_VALUE: Word = Word { en: "{value}%", tr: "%{value}" };
pub const VOICE_QUALITY_ROUTE: Word = Word { en: "Route", tr: "Yol" };
pub const VOICE_QUALITY_ROUTE_DIRECT: Word = Word { en: "Direct", tr: "Doğrudan" };
pub const VOICE_QUALITY_ROUTE_RELAY: Word = Word { en: "Through TURN", tr: "TURN üzerinden" };
pub const VOICE_QUALITY_ALONE: Word = Word { en: "Measured once someone else is in the channel.", tr: "Kanalda başka biri olunca ölçülür." };
pub const VOICE_QUALITY_MEASURING_DETAIL: Word = Word { en: "Waiting for enough audio to judge.", tr: "Değerlendirmek için yeterli ses bekleniyor." };
pub const MEMBER_LIST: Word = Word { en: "Member list", tr: "Üye listesi" };
pub const MEMBER_SHOW_LIST: Word = Word { en: "Show member list", tr: "Üye listesini göster" };
pub const MEMBER_HIDE_LIST: Word = Word { en: "Hide member list", tr: "Üye listesini gizle" };
pub const VOICE_QUALITY_DOWNLOAD_DIAGNOSTICS: Word = Word { en: "Download voice diagnostics (no audio recording)", tr: "Ses tanılama raporunu indir (ses kaydı içermez)" };
pub const VOICE_QUALITY_RECOVERING: Word = Word { en: "Recovering voice", tr: "Ses bağlantısı kurtarılıyor" };
pub const VOICE_QUALITY_RECOVERING_DETAIL: Word = Word { en: "Trying to restore an affected audio connection.", tr: "Etkilenen ses bağlantısı yeniden kurulmaya çalışılıyor." };
pub const VOICE_QUALITY_SYMPTOM_GAPS: Word = Word { en: "Expected speech is not arriving or playing.", tr: "Beklenen konuşma ulaşmıyor veya oynatılamıyor." };
pub const VOICE_QUALITY_UNSTABLE: Word = Word { en: "Unstable", tr: "Dalgalı" };
pub const VOICE_QUALITY_BREAKING: Word = Word { en: "Breaking", tr: "Kesiliyor" };
pub const VOICE_QUALITY_MEASURING: Word = Word { en: "Measuring voice", tr: "Ses ölçülüyor" };
pub const VOICE_QUALITY_SYMPTOM_NONE: Word = Word { en: "Voice is arriving cleanly.", tr: "Ses sorunsuz geliyor." };
pub const VOICE_QUALITY_SYMPTOM_LOSS: Word = Word { en: "Packets are being lost on the way to you, which is heard as crackle.", tr: "Paketler sana ulaşmadan kayboluyor, bu cızırtı olarak duyulur." };
pub const VOICE_QUALITY_SYMPTOM_JITTER: Word = Word { en: "The decoder is filling audio gaps, which can sound like crackle.", tr: "Ses çözücü sesteki boşlukları dolduruyor; bu, cızırtı olarak duyulabilir." };
pub const VOICE_QUALITY_SYMPTOM_SPEED_UP: Word = Word { en: "Audio is being dropped to catch up, which is heard as speech speeding up.", tr: "Gecikmeyi kapatmak için ses atlanıyor, bu konuşmanın hızlanması olarak duyulur." };
pub const VOICE_QUALITY_SYMPTOM_SLOW_DOWN: Word = Word { en: "Audio is being stretched to wait, which is heard as speech slowing down.", tr: "Beklemek için ses uzatılıyor, bu konuşmanın yavaşlaması olarak duyulur." };
pub const INVITE_ACCEPTED: Word = Word { en: "Invite accepted", tr: "Davet kabul edildi" };
pub const INVITE_ASK_OWNER: Word = Word { en: "Ask the owner for a new link.", tr: "Owner’dan yeni bir link iste." };
pub const INVITE_CHECKING: Word = Word { en: "Checking invite", tr: "Davet kontrol ediliyor" };
pub const INVITE_CHOOSE_NAME: Word = Word { en: "Choose the name friends will see.", tr: "Arkadaşlarının göreceği adı seç." };
pub const INVITE_CHOOSE_NICKNAME_ERROR: Word = Word { en: "Choose a nickname to join.", tr: "Katılmak için bir nick seç." };
pub const INVITE_CODE_LABEL: Word = Word { en: "Invite link or code", tr: "Davet linki veya kodu" };
pub const INVITE_SAVE_LINK: Word = Word { en: "Save this link before closing.", tr: "Kapatmadan önce bağlantıyı kaydet." };
pub const INVITE_COPY_LINK: Word = Word { en: "Copy link", tr: "Bağlantıyı kopyala" };
pub const INVITE_CREATE_ANOTHER: Word = Word { en: "Create another", tr: "Yeni davet oluştur" };
pub const INVITE_CREATE_FAILED: Word = Word { en: "Invite could not be created.", tr: "Davet oluşturulamadı." };
pub const INVITE_EXPIRY_REQUIRED: Word = Word { en: "A link that never expires takes the Manage invites permission. Choose an expiry.", tr: "Süresiz bağlantı için Davetleri yönet izni gerekir. Bir süre seç." };
pub const INVITE_LIMIT_REACHED: Word = Word { en: "You have too many active invite links. Revoke some before creating more.", tr: "Çok fazla etkin davet bağlantın var. Yenisini oluşturmadan önce bazılarını iptal et." };
pub const INVITE_CREATE_FOR: Word = Word { en: "Invite people to {server}", tr: "{server} sunucusuna kişi davet et" };
pub const INVITE_QUICK_COPY: Word = Word { en: "Anyone with the link can join until it expires or runs out of uses.", tr: "Linke sahip olan herkes, süresi dolana veya kullanım hakkı bitene kadar katılabilir." };
pub const INVITE_HUMAN_CHECK: Word = Word { en: "Human check", tr: "İnsan kontrolü" };
pub const INVITE_JOIN: Word = Word { en: "Join Voxly", tr: "Voxly’ye katıl" };
pub const INVITE_JOIN_SERVER_TITLE: Word = Word { en: "Join {server}", tr: "{server} sunucusuna katıl" };
pub const INVITE_JOIN_TITLE: Word = Word { en: "Join Voxly", tr: "Voxly’ye katıl" };
pub const INVITE_JOIN_EXISTING_COPY: Word = Word { en: "This invite will add the server to your existing account.", tr: "Bu davet sunucuyu mevcut hesabına ekleyecek." };
pub const INVITE_BACK_TO_HOME: Word = Word { en: "Back to home", tr: "Ana sayfaya dön" };
pub const INVITE_LINK_REQUIRED: Word = Word { en: "Invite link required", tr: "Davet linki gerekli" };
pub const INVITE_MISSING_COPY: Word = Word { en: "Voxly does not accept open signups. Use the private link the owner sent you.", tr: "Voxly açık kayıt kabul etmez. Owner’ın gönderdiği özel linki kullan." };
pub const INVITE_MISSING_TITLE: Word = Word { en: "Use your invite link", tr: "Davet linkini kullan" };
pub const INVITE_NICKNAME: Word = Word { en: "Nickname", tr: "Nick" };
pub const INVITE_ONE_USE_LEFT: Word = Word { en: "1 use left", tr: "1 kullanım kaldı" };
pub const INVITE_EXPIRY30M: Word = Word { en: "30 minutes", tr: "30 dakika" };
pub const INVITE_EXPIRY1H: Word = Word { en: "1 hour", tr: "1 saat" };
pub const INVITE_EXPIRY6H: Word = Word { en: "6 hours", tr: "6 saat" };
pub const INVITE_EXPIRY12H: Word = Word { en: "12 hours", tr: "12 saat" };
pub const INVITE_EXPIRY1D: Word = Word { en: "1 day", tr: "1 gün" };
pub const INVITE_EXPIRY7D: Word = Word { en: "7 days", tr: "7 gün" };
pub const INVITE_EXPIRY30D: Word = Word { en: "30 days", tr: "30 gün" };
pub const INVITE_EXPIRY_NEVER: Word = Word { en: "No expiry", tr: "Süresiz" };
pub const INVITE_ONE_USE: Word = Word { en: "1 use", tr: "1 kullanım" };
pub const INVITE_USE_COUNT: Word = Word { en: "{count} uses", tr: "{count} kullanım" };
pub const INVITE_UNLIMITED_USES: Word = Word { en: "Unlimited uses", tr: "Sınırsız kullanım" };
pub const INVITE_REMAINING_USES: Word = Word { en: "{count} uses remaining", tr: "{count} kullanım kaldı" };
pub const INVITE_INVITER: Word = Word { en: "Inviter", tr: "Davet eden" };
pub const INVITE_COUNTDOWN_DAYS: Word = Word { en: "{days}d {clock}", tr: "{days}g {clock}" };
pub const INVITE_USED_UNLIMITED: Word = Word { en: "{used} used / unlimited", tr: "{used} kullanıldı / sınırsız" };
pub const INVITE_USED_OF_LIMIT: Word = Word { en: "{used} / {limit} used", tr: "{used} / {limit} kullanıldı" };
pub const INVITE_PASTE_ERROR: Word = Word { en: "Paste the invite link or token.", tr: "Davet linkini veya kodunu yapıştır." };
pub const INVITE_ALREADY_MEMBER: Word = Word { en: "You are already a member of this server. The invite was not used.", tr: "Bu sunucuya zaten üyesin. Davet kullanılmadı." };
pub const INVITE_SERVER_BANNED: Word = Word { en: "This account is banned from the target server.", tr: "Bu hesabın hedef sunucuya erişimi yasaklanmış." };
pub const INVITE_PRIVATE_INVITE: Word = Word { en: "Private invite", tr: "Özel davet" };
pub const INVITE_READY: Word = Word { en: "Invite ready", tr: "Davet hazır" };
pub const INVITE_TURNSTILE_READY: Word = Word { en: "Ready when enabled", tr: "Etkinleşince hazır" };
pub const INVITE_TURNSTILE_FAILED: Word = Word { en: "Human check expired or could not be verified. Complete it again.", tr: "İnsan kontrolü süresi doldu veya doğrulanamadı. Yeniden tamamla." };
pub const INVITE_TURNSTILE_REQUIRED: Word = Word { en: "Complete the human check before joining.", tr: "Katılmadan önce insan kontrolünü tamamla." };
pub const INVITE_TURNSTILE_UNAVAILABLE: Word = Word { en: "Human check could not load. Disable blockers and try again.", tr: "İnsan kontrolü yüklenemedi. Engelleyicileri kapatıp tekrar dene." };
pub const INVITE_UNAVAILABLE: Word = Word { en: "Invite unavailable", tr: "Davet kullanılamıyor" };
pub const INVITE_UNAVAILABLE_ERROR: Word = Word { en: "Invite unavailable. Ask the owner for a new link.", tr: "Davet kullanılamıyor. Owner’dan yeni bir link iste." };
pub const INVITE_JOIN_SERVER: Word = Word { en: "Join server", tr: "Sunucuya katıl" };
pub const INVITE_MEMBER_COUNT: Word = Word { en: "{count} members", tr: "{count} üye" };
pub const INVITE_ONE_MEMBER: Word = Word { en: "1 member", tr: "1 üye" };
pub const INVITE_ONLINE_COUNT: Word = Word { en: "{count} online", tr: "{count} çevrimiçi" };
pub const INVITE_FORK_TITLE: Word = Word { en: "Have you used Voxly before?", tr: "Daha önce Voxly kullandın mı?" };
pub const INVITE_FORK_NEW: Word = Word { en: "No, this is my first time", tr: "Hayır, ilk kez" };
pub const INVITE_FORK_NEW_COPY: Word = Word { en: "Pick a nickname and join.", tr: "Bir takma ad seç ve katıl." };
pub const INVITE_FORK_EXISTING: Word = Word { en: "Yes, I have an account", tr: "Evet, hesabım var" };
pub const INVITE_FORK_EXISTING_COPY: Word = Word { en: "Confirm it from your other device.", tr: "Diğer cihazından onayla." };
pub const INVITE_LINK_THEN_JOIN: Word = Word { en: "Once your other device approves, you join {server} as yourself.", tr: "Diğer cihazın onaylayınca {server} sunucusuna kendi hesabınla katılırsın." };
pub const INVITE_BACK: Word = Word { en: "Back", tr: "Geri" };
pub const INVITE_SHOW_INVITE: Word = Word { en: "Show invite", tr: "Daveti göster" };
pub const INVITE_OPENING_APP: Word = Word { en: "Opening the Voxly app…", tr: "Voxly uygulaması açılıyor…" };
pub const INVITE_OPENED_IN_APP: Word = Word { en: "Opened in the Voxly app ✓", tr: "Voxly uygulamasında açıldı ✓" };
pub const INVITE_OPENED_IN_APP_COPY: Word = Word { en: "Press Join server there.", tr: "Orada Sunucuya katıl’a bas." };
pub const INVITE_CONTINUE_IN_BROWSER: Word = Word { en: "Continue in this browser instead", tr: "Onun yerine bu tarayıcıda devam et" };
pub const INVITE_OPEN_IN_APP: Word = Word { en: "Open in the Voxly app", tr: "Voxly uygulamasında aç" };
pub const INVITE_OR_USE_CODE: Word = Word { en: "No app on this computer? Enter the code from your other device below.", tr: "Bu bilgisayarda uygulama yok mu? Diğer cihazındaki kodu aşağıya gir." };
pub const INVITE_APP_DID_NOT_OPEN: Word = Word { en: "The app didn't open. Use the code below instead.", tr: "Uygulama açılmadı. Bunun yerine aşağıdaki kodu kullan." };
pub const SERVER_JOIN_OPEN: Word = Word { en: "Join a server", tr: "Bir sunucuya katıl" };
pub const SERVER_JOIN_TITLE: Word = Word { en: "Join a server", tr: "Bir sunucuya katıl" };
pub const SERVER_JOIN_COPY: Word = Word { en: "Paste the invite link or code someone sent you.", tr: "Sana gönderilen davet linkini veya kodunu yapıştır." };
pub const SERVER_JOIN_CONTINUE: Word = Word { en: "Continue", tr: "Devam" };
pub const SERVER_JOIN_INVALID: Word = Word { en: "That is not an invite link or code.", tr: "Bu bir davet linki veya kodu değil." };
pub const SERVER_JOIN_ELSEWHERE: Word = Word { en: "This invite is for another Voxly at {host}. Accounts there are separate from this one.", tr: "Bu davet {host} adresindeki başka bir Voxly için. Oradaki hesaplar buradakinden ayrıdır." };
pub const SERVER_JOIN_ELSEWHERE_OPEN: Word = Word { en: "Open it in a new tab", tr: "Yeni sekmede aç" };
pub const SERVER_JOIN_ELSEWHERE_DESKTOP: Word = Word { en: "To join it, add {host} from the Voxly home screen.", tr: "Katılmak için {host} adresini Voxly ana ekranından ekle." };
pub const SERVER_JOIN_COPY_ADDRESS: Word = Word { en: "Copy address", tr: "Adresi kopyala" };
pub const SERVER_JOIN_COPIED: Word = Word { en: "Address copied", tr: "Adres kopyalandı" };
pub const LANDING_BRAND_SUBTITLE: Word = Word { en: "Private chat, hosted by you.", tr: "Özel sohbet, kendi sunucunda." };
pub const LANDING_COPY: Word = Word { en: "Bring your group together with private chat, voice, video, and screen sharing. Host Voxly yourself and invite only who belongs.", tr: "Grubunla yazış, konuş, ekranını paylaş. İçeri yalnızca davet ettiklerin girsin." };
pub const LANDING_FEATURES: Word = Word { en: "How Voxly works", tr: "Voxly nasıl çalışır" };
pub const LANDING_HAVE_INVITE: Word = Word { en: "I have an invite", tr: "Davetim var" };
pub const LANDING_INVITE_CTA: Word = Word { en: "Join with an invite", tr: "Davetle katıl" };
pub const LANDING_LABEL: Word = Word { en: "For your group. On your terms.", tr: "Arkadaş grubun için özel sohbet." };
pub const LANDING_LOW_FOOTPRINT_COPY: Word = Word { en: "Built for one modest VPS, SQLite, one Node process, and no background services that do not serve the room.", tr: "Tek mütevazı VPS, SQLite, tek Node process ve oda için gerekli olmayan arka plan servisleri olmadan tasarlandı." };
pub const LANDING_LOW_FOOTPRINT_TITLE: Word = Word { en: "Runs lean", tr: "Hafif çalışır" };
pub const LANDING_NAV: Word = Word { en: "Landing navigation", tr: "Landing navigasyonu" };
pub const LANDING_OWNER_NOTE: Word = Word { en: "Owner access stays on the same device; recovery is created from the server shell.", tr: "Owner erişimi aynı cihazda kalır; kurtarma linki sunucu shell üzerinden üretilir." };
pub const SHELL_WORKSPACE_NAVIGATION: Word = Word { en: "Workspace navigation", tr: "Çalışma alanı gezinmesi" };
pub const MEMBER_SEARCH: Word = Word { en: "Search members", tr: "Üyelerde ara" };
pub const MEMBER_NO_RESULTS: Word = Word { en: "No members match your search.", tr: "Aramana uygun üye yok." };
pub const LANDING_PRIVATE_ACCESS_COPY: Word = Word { en: "No public registration. Friends join through owner-issued links with configurable expiry and use limits.", tr: "Açık kayıt yok. Arkadaşlar owner’ın süre ve kullanım limiti belirlediği davet linkleriyle katılır." };
pub const LANDING_PRIVATE_ACCESS_TITLE: Word = Word { en: "Invite only", tr: "Davetle katılım" };
pub const LANDING_SELF_HOSTED_COPY: Word = Word { en: "Text lives on your VPS. Voice is designed P2P first, with your own TURN fallback when needed.", tr: "Yazılı sohbet VPS’inde kalır. Ses P2P öncelikli, gerekirse kendi TURN fallback’in kullanılır." };
pub const LANDING_SELF_HOSTED_TITLE: Word = Word { en: "Your server", tr: "Sunucu senin" };
pub const LANDING_SELF_HOST_CTA: Word = Word { en: "Self-host Voxly", tr: "Voxly'yi kendin barındır" };
pub const LANDING_TITLE: Word = Word { en: "Your group, your space.", tr: "Arkadaş grubun burada." };
pub const LANDING_VOICE_READY_COPY: Word = Word { en: "Talk with peer-to-peer voice, video, and screen sharing.", tr: "Eşler arası ses, görüntü ve ekran paylaşımıyla konuş." };
pub const LANDING_VOICE_READY_TITLE: Word = Word { en: "Voice and video", tr: "Ses ve görüntü" };
pub const OWNER_ACCESS: Word = Word { en: "Access", tr: "Erişim" };
pub const OWNER_ACCESS_LINK: Word = Word { en: "Create access link", tr: "Erişim linki oluştur" };
pub const OWNER_ACCESS_LINK_COPY: Word = Word { en: "Expires {expiry}. It can be used once.", tr: "{expiry} tarihinde biter. Yalnızca bir kez kullanılabilir." };
pub const OWNER_ACCESS_LINK_FAILED: Word = Word { en: "Access link could not be created.", tr: "Erişim linki oluşturulamadı." };
pub const OWNER_ACCESS_LINK_FOR: Word = Word { en: "Access link for {nickname}", tr: "{nickname} için erişim linki" };
pub const OWNER_ACTION_FAILED: Word = Word { en: "This action could not be completed.", tr: "Bu işlem tamamlanamadı." };
pub const OWNER_BAN_CONFIRM: Word = Word { en: "Ban {nickname}?", tr: "{nickname} yasaklansın mı?" };
pub const OWNER_INVITE_TABLE_COPY: Word = Word { en: "Manage links for this server.", tr: "Bu sunucunun davet linklerini yönet." };
pub const OWNER_MEMBER_TABLE_COPY: Word = Word { en: "Assign the invite role, moderate voice, or revoke access.", tr: "Davet rolünü ata, sesi yönet veya erişimi kaldır." };
pub const OWNER_NO_INVITES: Word = Word { en: "No active invites", tr: "Etkin davet yok" };
pub const OWNER_NOTE_DELEGATION: Word = Word { en: "Members with the invite role can create links but cannot list or revoke them.", tr: "Davet rolü olan üyeler link oluşturabilir ama linkleri listeleyemez veya iptal edemez." };
pub const OWNER_REVOKE_INVITE_TITLE: Word = Word { en: "Revoke invite?", tr: "Davet iptal edilsin mi?" };
pub const OWNER_SECTION_OVERVIEW: Word = Word { en: "Overview", tr: "Genel bakış" };
pub const OWNER_STAT_ACTIVE_INVITES: Word = Word { en: "Active invites", tr: "Aktif davet" };
pub const OWNER_CREATE_COPY: Word = Word { en: "Set an expiry and use limit.", tr: "Süreyi ve kullanım limitini seç." };
pub const OWNER_CREATE_INVITE_FOR: Word = Word { en: "Invite to {server}", tr: "{server} sunucusuna davet" };
pub const OWNER_TARGET_SERVER: Word = Word { en: "Target server", tr: "Hedef sunucu" };
pub const OWNER_COPIED: Word = Word { en: "Invite link copied.", tr: "Davet linki kopyalandı." };
pub const OWNER_COPY_FAILED: Word = Word { en: "Invite link could not be copied.", tr: "Davet linki kopyalanamadı." };
pub const OWNER_CREATED: Word = Word { en: "Invite created.", tr: "Davet oluşturuldu." };
pub const OWNER_DATA_ERROR: Word = Word { en: "Owner data could not be loaded.", tr: "Owner verileri yüklenemedi." };
pub const OWNER_END_SESSION_CONFIRM: Word = Word { en: "End {nickname}'s session?", tr: "{nickname} oturumu bitirilsin mi?" };
pub const OWNER_EXPIRES_AFTER: Word = Word { en: "Expires after", tr: "Şu sürede biter" };
pub const OWNER_HERO_COPY: Word = Word { en: "Manage invite-only access, active sessions, and the moderation actions a private room needs.", tr: "Davetli erişimi, aktif oturumları ve küçük bir özel oda için gereken moderasyon işlemlerini yönet." };
pub const OWNER_HIDE_LINK: Word = Word { en: "Hide full link", tr: "Tam linki gizle" };
pub const OWNER_INVITES: Word = Word { en: "Invites", tr: "Davetler" };
pub const OWNER_INVITE_LABEL: Word = Word { en: "Short name", tr: "Kısa isim" };
pub const OWNER_INVITE_LABEL_PLACEHOLDER: Word = Word { en: "Ada, duo partner, work laptop...", tr: "Ada, duo partner, iş laptopu..." };
pub const OWNER_INVITE_LABEL_REQUIRED: Word = Word { en: "Add a short name for this invite.", tr: "Bu davet için kısa bir isim ekle." };
pub const OWNER_NEW_INVITE_LINK: Word = Word { en: "New invite link", tr: "Yeni davet linki" };
pub const OWNER_NEW_INVITE_LINK_COPY: Word = Word { en: "Copy this now. Voxly stores only its hash.", tr: "Bunu şimdi kopyala. Voxly yalnızca hash'ini saklar." };
pub const OWNER_NORMAL_VIEW: Word = Word { en: "Normal member view", tr: "Normal üye görünümü" };
pub const OWNER_NORMAL_VIEW_COPY: Word = Word { en: "Invite and ban controls are omitted from the regular app shell.", tr: "Davet ve ban kontrolleri normal uygulama kabuğunda gösterilmez." };
pub const OWNER_PANEL: Word = Word { en: "Owner panel", tr: "Owner paneli" };
pub const OWNER_POLICY_COPY: Word = Word { en: "Manage access and keep your group private.", tr: "Erişimi yönet, grubunu özel tut." };
pub const OWNER_POLICY_TITLE: Word = Word { en: "Small-room policy", tr: "Küçük oda politikası" };
pub const OWNER_REVOKE_CONFIRM: Word = Word { en: "Revoke this invite?", tr: "Bu davet iptal edilsin mi?" };
pub const OWNER_REVOKE_FAILED: Word = Word { en: "Invite could not be revoked.", tr: "Davet iptal edilemedi." };
pub const OWNER_INSTALLATION_HEADING: Word = Word { en: "Installation", tr: "Kurulum" };
pub const OWNER_INSTALLATION_SCOPE: Word = Word { en: "Covers every server in this installation", tr: "Bu kurulumdaki tüm sunucuları kapsar" };
pub const OWNER_CREATED_BY: Word = Word { en: "Created by", tr: "Oluşturan" };
pub const OWNER_NO_ACTIVE_INVITES: Word = Word { en: "Create one to bring someone in.", tr: "Birini davet etmek için yeni bir tane oluştur." };
pub const INVITE_TRAIL_STATE_ACTIVE: Word = Word { en: "Active", tr: "Etkin" };
pub const INVITE_TRAIL_STATE_KICKED: Word = Word { en: "Kicked", tr: "Atıldı" };
pub const INVITE_TRAIL_STATE_BANNED: Word = Word { en: "Banned", tr: "Yasaklı" };
pub const INVITE_TRAIL_STATE_DELETED: Word = Word { en: "Deleted", tr: "Silindi" };
pub const OWNER_ACCOUNTS_JOINED_WITH: Word = Word { en: "Joined {date} with invite {invite}", tr: "{date} tarihinde {invite} davetiyle katıldı" };
pub const OWNER_ACCOUNTS_NO_INVITE_ON_RECORD: Word = Word { en: "No invite on record", tr: "Kayıtlı davet yok" };
pub const OWNER_ACCOUNTS_PEOPLE_INVITED: Word = Word { en: "People they invited", tr: "Davet ettikleri" };
pub const OWNER_ACCOUNTS_NO_PEOPLE_INVITED: Word = Word { en: "Nobody has joined through their invites.", tr: "Davetleriyle henüz kimse katılmadı." };
pub const OWNER_ACCOUNTS_INVITED_THROUGH: Word = Word { en: "{invite} · joined {date}", tr: "{invite} · katıldı: {date}" };
pub const OWNER_ACCOUNTS_OPEN_ACCOUNT: Word = Word { en: "Open {nickname}'s account", tr: "{nickname} hesabını aç" };
pub const OWNER_REVEAL_LINK: Word = Word { en: "Reveal full link", tr: "Tam linki göster" };
pub const OWNER_SESSION_DETAIL: Word = Word { en: "Owner controls visible", tr: "Owner kontrolleri görünür" };
pub const OWNER_SERVER_CONTEXT_COPY: Word = Word { en: "Every invite, member, and moderation action below applies to this server.", tr: "Aşağıdaki tüm davet, üye ve moderasyon işlemleri bu sunucuya uygulanır." };
pub const OWNER_SERVER_CONTEXT_LABEL: Word = Word { en: "Selected server", tr: "Seçili sunucu" };
pub const OWNER_SERVER_CONTEXT_TITLE: Word = Word { en: "Server management", tr: "Sunucu yönetimi" };
pub const OWNER_TITLE: Word = Word { en: "Owner controls", tr: "Owner kontrolleri" };
pub const OWNER_UNLABELED_INVITE: Word = Word { en: "Unlabeled invite", tr: "İsimsiz davet" };
pub const OWNER_USES: Word = Word { en: "Uses", tr: "Kullanım" };
pub const OWNER_MAX_USES: Word = Word { en: "Maximum uses", tr: "Azami kullanım" };
pub const SERVER_CREATE: Word = Word { en: "Create server", tr: "Sunucu oluştur" };
pub const SERVER_CREATE_FAILED: Word = Word { en: "Server could not be created.", tr: "Sunucu oluşturulamadı." };
pub const SERVER_CREATING: Word = Word { en: "Creating…", tr: "Oluşturuluyor…" };
pub const SERVER_LABEL: Word = Word { en: "Server", tr: "Sunucu" };
pub const SERVER_NAME: Word = Word { en: "Server name", tr: "Sunucu adı" };
pub const SERVER_NAME_LENGTH: Word = Word { en: "Use between 2 and 64 characters.", tr: "2 ile 64 karakter arasında kullanın." };
pub const SERVER_NAME_REQUIRED: Word = Word { en: "Enter a server name.", tr: "Bir sunucu adı gir." };
pub const SERVER_RENAME: Word = Word { en: "Rename server", tr: "Sunucu adını değiştir" };
pub const SERVER_RENAME_COPY: Word = Word { en: "Updates the name for everyone.", tr: "Yeni ad herkese yansır." };
pub const SERVER_RENAME_FAILED: Word = Word { en: "Server name could not be updated.", tr: "Sunucu adı güncellenemedi." };
pub const SERVER_RENAMED: Word = Word { en: "Server name updated.", tr: "Sunucu adı güncellendi." };
pub const SERVER_DELETE: Word = Word { en: "Delete server", tr: "Sunucuyu sil" };
pub const SERVER_DELETE_COPY: Word = Word { en: "This permanently deletes every channel, message, invite, and membership in this server.", tr: "Bu işlem sunucudaki tüm kanalları, mesajları, davetleri ve üyelikleri kalıcı olarak siler." };
pub const SERVER_DELETE_TITLE: Word = Word { en: "Delete {server}?", tr: "{server} silinsin mi?" };
pub const SERVER_LAST_SERVER: Word = Word { en: "You must keep at least one server you own.", tr: "Sahibi olduğun en az bir sunucu kalmalı." };
pub const SERVER_SWITCH_FAILED: Word = Word { en: "Could not switch servers. Try again.", tr: "Sunucu değiştirilemedi. Tekrar dene." };
pub const SERVER_SWITCHER: Word = Word { en: "Server switcher", tr: "Sunucu seçici" };
pub const OWNER_CLAIM_CHECKING: Word = Word { en: "Checking owner claim", tr: "Owner claim kontrol ediliyor" };
pub const OWNER_CLAIM_CHECKING_COPY: Word = Word { en: "This link can only be used once.", tr: "Bu link yalnızca bir kez kullanılabilir." };
pub const OWNER_CLAIM_COPY: Word = Word { en: "Use the short-lived link printed by the server CLI.", tr: "Sunucu CLI çıktısındaki kısa ömürlü linki kullan." };
pub const OWNER_CLAIM_INVALID: Word = Word { en: "Owner claim unavailable", tr: "Owner claim kullanılamıyor" };
pub const OWNER_CLAIM_INVALID_COPY: Word = Word { en: "Create a new owner claim from the server shell.", tr: "Sunucu shell üzerinden yeni bir owner claim oluştur." };
pub const OWNER_CLAIM_LABEL: Word = Word { en: "Owner setup", tr: "Owner kurulumu" };
pub const OWNER_CLAIM_TITLE: Word = Word { en: "Claim owner session", tr: "Owner oturumunu al" };
pub const ROOM_CAMERA_RESERVED: Word = Word { en: "Reserved for later camera rollout", tr: "Sonraki kamera sürümü için ayrıldı" };
pub const ROOM_CAMERA_TILE: Word = Word { en: "Camera tile area", tr: "Kamera alanı" };
pub const ROOM_CHAT_PLACEHOLDER: Word = Word { en: "Send a short update...", tr: "Kısa bir mesaj gönder..." };
pub const ROOM_DELETE_MESSAGE_CONFIRM: Word = Word { en: "Delete this message?", tr: "Bu mesaj silinsin mi?" };
pub const ROOM_EDITED_AT: Word = Word { en: "Edited {time}", tr: "Düzenlendi: {time}" };
pub const ROOM_EMBED_TITLE: Word = Word { en: "{provider} preview", tr: "{provider} önizlemesi" };
pub const ROOM_PREVIEW_OFF: Word = Word { en: "Preview off", tr: "Önizleme kapalı" };
pub const ROOM_PREVIEW_SHOW_ONCE: Word = Word { en: "Show once", tr: "Bir kez göster" };
pub const ROOM_PREVIEW_SETTINGS: Word = Word { en: "Settings", tr: "Ayarlar" };
pub const ROOM_ACTIONS_FOR: Word = Word { en: "Actions for {channel}", tr: "{channel} işlemleri" };
pub const ROOM_CHANNELS: Word = Word { en: "Channels", tr: "Kanallar" };
pub const ROOM_CHANNEL_ACTIONS: Word = Word { en: "Channel actions", tr: "Kanal işlemleri" };
pub const ROOM_DELETE_CHANNEL: Word = Word { en: "Delete channel", tr: "Kanalı sil" };
pub const ROOM_UNCATEGORIZED: Word = Word { en: "Uncategorized", tr: "Kategorisiz" };
pub const ROOM_DELETE_COPY: Word = Word { en: "This permanently deletes the channel and all of its messages.", tr: "Bu işlem kanalı ve tüm mesajlarını kalıcı olarak siler." };
pub const ROOM_DELETE_TITLE: Word = Word { en: "Delete {channel}?", tr: "{channel} silinsin mi?" };
pub const ROOM_LAST_ROOM: Word = Word { en: "A server must keep at least one channel.", tr: "Bir sunucuda en az bir kanal kalmalı." };
pub const ROOM_GENERAL_TALK: Word = Word { en: "General talk for the group", tr: "Grup için genel sohbet" };
pub const ROOM_IN_LOBBY: Word = Word { en: "in Lobby voice", tr: "Lobby ses odasında" };
pub const ROOM_JOIN_VOICE: Word = Word { en: "Join voice", tr: "Sese katıl" };
pub const ROOM_JOIN_CURRENT_VOICE: Word = Word { en: "Join this voice room", tr: "Bu ses odasına katıl" };
pub const ROOM_LOBBY_VOICE: Word = Word { en: "Lobby voice", tr: "Lobby ses" };
pub const MEMBER_MOVE_TO: Word = Word { en: "Move to", tr: "Taşı" };
pub const MEMBER_MOVE_FAILED: Word = Word { en: "The member could not be moved.", tr: "Üye taşınamadı." };
pub const ROOM_AFK_MUTED: Word = Word { en: "Muted in the AFK channel", tr: "AFK kanalında susturuldu" };
pub const PRESENCE_ONLINE: Word = Word { en: "Online", tr: "Çevrimiçi" };
pub const PRESENCE_IDLE: Word = Word { en: "Idle", tr: "Boşta" };
pub const PRESENCE_OFFLINE: Word = Word { en: "Offline", tr: "Çevrimdışı" };
pub const PRESENCE_DND: Word = Word { en: "Do Not Disturb", tr: "Rahatsız Etmeyin" };
pub const PRESENCE_INVISIBLE: Word = Word { en: "Invisible", tr: "Görünmez" };
pub const PRESENCE_SET_STATUS: Word = Word { en: "Status: {status}", tr: "Durum: {status}" };
pub const PRESENCE_STATUS_MENU: Word = Word { en: "Set your status", tr: "Durumunu ayarla" };
pub const PRESENCE_DND_DESCRIPTION: Word = Word { en: "You won't get message sounds or alerts", tr: "Mesaj sesleri ve bildirimleri almazsın" };
pub const PRESENCE_INVISIBLE_DESCRIPTION: Word = Word { en: "You'll appear offline", tr: "Çevrimdışı görünürsün" };
pub const PRESENCE_UNTIL: Word = Word { en: "Until {time}", tr: "Bitiş: {time}" };
pub const PRESENCE_FOR15M: Word = Word { en: "For 15 minutes", tr: "15 dakika boyunca" };
pub const PRESENCE_FOR1H: Word = Word { en: "For 1 hour", tr: "1 saat boyunca" };
pub const PRESENCE_FOR8H: Word = Word { en: "For 8 hours", tr: "8 saat boyunca" };
pub const PRESENCE_FOR24H: Word = Word { en: "For 24 hours", tr: "24 saat boyunca" };
pub const PRESENCE_FOR3D: Word = Word { en: "For 3 days", tr: "3 gün boyunca" };
pub const PRESENCE_FOREVER: Word = Word { en: "Forever", tr: "Süresiz" };
pub const PRESENCE_DURATION_MENU: Word = Word { en: "How long to stay {status}", tr: "{status} ne kadar sürsün" };
pub const OWNER_AFK_TIMEOUT: Word = Word { en: "Show as idle after", tr: "Boşta gösterme süresi" };
pub const OWNER_AFK_TIMEOUT_HINT: Word = Word { en: "Mark inactive members as idle. In the desktop app, a member idle this long, and for at least 30 minutes, is moved to the AFK channel.", tr: "Aktif olmayan üyeleri boşta göster. Masaüstü uygulamasında bu süre kadar ve en az 30 dakika boşta kalan üye AFK kanalına taşınır." };
pub const OWNER_AFK_TIMEOUT_MINUTES: Word = Word { en: "{count} minutes", tr: "{count} dakika" };
pub const OWNER_AFK_TIMEOUT_ONE_HOUR: Word = Word { en: "1 hour", tr: "1 saat" };
pub const OWNER_AFK_TIMEOUT_HOURS: Word = Word { en: "{count} hours", tr: "{count} saat" };
pub const OWNER_AFK_TIMEOUT_FAILED: Word = Word { en: "The AFK timeout could not be saved.", tr: "AFK süresi kaydedilemedi." };
pub const OWNER_WELCOME_NOTICES: Word = Word { en: "Welcome new members", tr: "Yeni üyelere hoş geldin de" };
pub const OWNER_WELCOME_NOTICES_HINT: Word = Word { en: "Posts a welcome line when someone joins through an invite.", tr: "Biri davetle katıldığında bir hoş geldin satırı paylaşır." };
pub const OWNER_WELCOME_ROOM: Word = Word { en: "Welcome channel", tr: "Hoş geldin kanalı" };
pub const OWNER_WELCOME_ROOM_TOP: Word = Word { en: "Top text channel", tr: "En üstteki metin kanalı" };
pub const OWNER_WELCOME_FAILED: Word = Word { en: "The welcome setting could not be saved.", tr: "Hoş geldin ayarı kaydedilemedi." };
pub const ROOM_MESSAGE_COULD_NOT_SEND: Word = Word { en: "Message could not be sent.", tr: "Mesaj gönderilemedi." };
pub const ROOM_REPLY: Word = Word { en: "Reply", tr: "Yanıtla" };
pub const ROOM_REPLY_TO: Word = Word { en: "Reply to {nickname}", tr: "{nickname} kişisine yanıt ver" };
pub const ROOM_REPLYING_TO: Word = Word { en: "Replying to {nickname}", tr: "{nickname} kişisine yanıt veriliyor" };
pub const ROOM_REPLY_CANCEL: Word = Word { en: "Cancel reply", tr: "Yanıtı iptal et" };
pub const ROOM_REPLY_DELETED: Word = Word { en: "Original message was deleted", tr: "Yanıtlanan mesaj silinmiş" };
pub const ROOM_REPLY_JUMP_TO: Word = Word { en: "Go to the message from {nickname}", tr: "{nickname} kişisinin mesajına git" };
pub const ROOM_MESSAGE_NOT_SENT: Word = Word { en: "Not sent", tr: "Gönderilemedi" };
pub const ROOM_MESSAGE_RETRY: Word = Word { en: "Try again", tr: "Tekrar dene" };
pub const ROOM_MESSAGE_DISCARD: Word = Word { en: "Discard", tr: "Vazgeç" };
pub const ROOM_MESSAGE_COULD_NOT_DELETE: Word = Word { en: "Message could not be deleted.", tr: "Mesaj silinemedi." };
pub const ROOM_MESSAGE_COULD_NOT_DELETE_SESSION: Word = Word { en: "Message could not be deleted. Your browser session may have changed.", tr: "Mesaj silinemedi. Tarayıcı oturumun değişmiş olabilir." };
pub const ROOM_MESSAGE_LABEL: Word = Word { en: "Message #{room}", tr: "#{room} mesajı" };
pub const ROOM_MESSAGE_ACTIONS: Word = Word { en: "Message actions", tr: "Mesaj işlemleri" };
pub const CHAT_COPY_SELECTION: Word = Word { en: "Copy selection", tr: "Seçimi kopyala" };
pub const CHAT_COPY_TEXT: Word = Word { en: "Copy text", tr: "Metni kopyala" };
pub const CHAT_COPY_FAILED: Word = Word { en: "Could not copy that text.", tr: "Bu metin kopyalanamadı." };
pub const ROOM_MESSAGES: Word = Word { en: "Messages", tr: "Mesajlar" };
pub const ROOM_NEW_MESSAGES: Word = Word { en: "New messages", tr: "Yeni mesajlar" };
pub const ROOM_NO_ACTIVE_VOICE: Word = Word { en: "No active voice room", tr: "Aktif ses odası yok" };
pub const ROOM_NO_ACTIVE_VOICE_COPY: Word = Word { en: "You left Lobby voice. Pick a room from the channel list when the group starts again.", tr: "Lobby ses odasından ayrıldın. Grup tekrar başladığında kanal listesinden bir oda seç." };
pub const ROOM_NO_CAMERA: Word = Word { en: "No camera", tr: "Kamera yok" };
pub const ROOM_NO_MESSAGES: Word = Word { en: "No messages here yet", tr: "Burada henüz mesaj yok" };
pub const ROOM_LOADING_MESSAGES: Word = Word { en: "Loading messages", tr: "Mesajlar yükleniyor" };
pub const ROOM_NO_MESSAGES_COPY: Word = Word { en: "This room is ready when someone has something worth keeping out of voice.", tr: "Ses dışında saklanmaya değer bir şey olduğunda bu oda hazır." };
pub const ROOM_OPEN_CHAT: Word = Word { en: "Open chat", tr: "Sohbeti aç" };
pub const ROOM_PUSH_TO_MUTE: Word = Word { en: "{count} connected - push-to-mute optional", tr: "{count} bağlı - push-to-mute isteğe bağlı" };
pub const ROOM_ROOM_STATE: Word = Word { en: "Room state", tr: "Oda durumu" };
pub const ROOM_SCREEN_RESERVED: Word = Word { en: "Reserved for the first active share", tr: "İlk aktif paylaşım için ayrıldı" };
pub const ROOM_SCREEN_SHARE_AREA: Word = Word { en: "Screen share area", tr: "Ekran paylaşım alanı" };
pub const ROOM_SOCKET_FALLBACK: Word = Word { en: "Socket fallback ready", tr: "Socket fallback hazır" };
pub const ROOM_SOCKET_FALLBACK_COPY: Word = Word { en: "Controls stay fixed while the room reconnects.", tr: "Oda yeniden bağlanırken kontroller sabit kalır." };
pub const ROOM_SUPPRESS_EMBED: Word = Word { en: "Remove {provider} preview", tr: "{provider} önizlemesini kaldır" };
pub const ROOM_SUPPRESS_EMBED_CONFIRM: Word = Word { en: "Remove preview", tr: "Önizlemeyi kaldır" };
pub const ROOM_SUPPRESS_EMBED_COPY: Word = Word { en: "The link will remain, but this preview will disappear for everyone in the room.", tr: "Link kalacak ancak bu önizleme odadaki herkesten kaldırılacak." };
pub const ROOM_SUPPRESS_EMBED_ERROR: Word = Word { en: "Preview could not be removed.", tr: "Önizleme kaldırılamadı." };
pub const ROOM_SUPPRESS_EMBED_TITLE: Word = Word { en: "Remove this preview?", tr: "Bu önizleme kaldırılsın mı?" };
pub const ROOM_TEXT_ROOMS: Word = Word { en: "Text channels", tr: "Metin kanalları" };
pub const ROOM_TODAY: Word = Word { en: "Today", tr: "Bugün" };
pub const ROOM_VOICE_ROOMS: Word = Word { en: "Voice channels", tr: "Ses kanalları" };
pub const ROOM_WRITE_BEFORE_SENDING: Word = Word { en: "Write a message before sending.", tr: "Göndermeden önce bir mesaj yaz." };
pub const SHELL_ACCOUNT_MENU: Word = Word { en: "{nickname} account menu", tr: "{nickname} hesap menüsü" };
pub const SHELL_COPY_MENTION_CODE: Word = Word { en: "Copy mention code", tr: "Bahsetme kodunu kopyala" };
pub const SHELL_MENTION_CODE_COPIED: Word = Word { en: "Copied", tr: "Kopyalandı" };
pub const SHELL_MENTION_CODE_COPY_FAILED: Word = Word { en: "Could not copy", tr: "Kopyalanamadı" };
pub const SHELL_EDIT_PROFILE: Word = Word { en: "Edit profile", tr: "Profili düzenle" };
pub const PROFILE_TITLE: Word = Word { en: "Profile", tr: "Profil" };
pub const PROFILE_PREVIEW_LABEL: Word = Word { en: "Profile preview", tr: "Profil önizlemesi" };
pub const PROFILE_PREVIEWING: Word = Word { en: "Previewing on", tr: "Önizlenen sunucu" };
pub const PROFILE_ACCOUNT_NICKNAME: Word = Word { en: "Account nickname", tr: "Hesap takma adı" };
pub const PROFILE_ACCOUNT_NICKNAME_HINT: Word = Word { en: "Shown on every server where you haven't set a nickname.", tr: "Takma ad belirlemediğin her sunucuda bu ad görünür." };
pub const PROFILE_SERVER_NICKNAMES: Word = Word { en: "Server nicknames", tr: "Sunucu takma adları" };
pub const PROFILE_SERVER_NICKNAMES_HINT: Word = Word { en: "Leave a field empty to use {nickname} on that server.", tr: "O sunucuda {nickname} adını kullanmak için alanı boş bırak." };
pub const PROFILE_NICKNAME_FOR: Word = Word { en: "Nickname on {server}", tr: "{server} sunucusundaki takma ad" };
pub const PROFILE_CLEAR_NICKNAME: Word = Word { en: "Clear nickname on {server}", tr: "{server} sunucusundaki takma adı temizle" };
pub const UNSAVED_MESSAGE: Word = Word { en: "Careful, you have unsaved changes!", tr: "Dikkat, kaydedilmemiş değişikliklerin var!" };
pub const PROFILE_UNSAVED_BLOCKED: Word = Word { en: "Save or reset your changes before closing.", tr: "Kapatmadan önce değişikliklerini kaydet veya sıfırla." };
pub const UNSAVED_RESET: Word = Word { en: "Reset", tr: "Sıfırla" };
pub const UNSAVED_SAVE: Word = Word { en: "Save changes", tr: "Değişiklikleri kaydet" };
pub const UNSAVED_SAVING: Word = Word { en: "Saving…", tr: "Kaydediliyor…" };
pub const PROFILE_LOAD_FAILED: Word = Word { en: "Your servers could not be loaded.", tr: "Sunucuların yüklenemedi." };
pub const PROFILE_RETRY: Word = Word { en: "Try again", tr: "Tekrar dene" };
pub const PROFILE_NO_SERVERS: Word = Word { en: "You're not in any server yet.", tr: "Henüz hiçbir sunucuda değilsin." };
pub const SHELL_LOCAL: Word = Word { en: "local", tr: "yerel" };
pub const SHELL_MEMBER_SESSION: Word = Word { en: "Member session", tr: "Üye oturumu" };
pub const SHELL_NO_VOICE: Word = Word { en: "No active voice room", tr: "Aktif ses odası yok" };
pub const SHELL_OWNER_SESSION: Word = Word { en: "Owner session", tr: "Owner oturumu" };
pub const SHELL_SKIP: Word = Word { en: "Skip to main content", tr: "Ana içeriğe geç" };
pub const SOCKET_CONNECTING: Word = Word { en: "connecting", tr: "bağlanıyor" };
pub const SOCKET_LIVE: Word = Word { en: "socket live", tr: "socket canlı" };
pub const SOCKET_OFFLINE: Word = Word { en: "offline", tr: "çevrimdışı" };
pub const SOCKET_RECONNECTING: Word = Word { en: "reconnecting", tr: "yeniden bağlanıyor" };
pub const STATUS_CLAIMED: Word = Word { en: "claimed", tr: "kullanıldı" };
pub const STATUS_DEAFENED: Word = Word { en: "Deafened", tr: "Sağırlaştırıldı" };
pub const STATUS_DESKTOP: Word = Word { en: "desktop", tr: "masaüstü" };
pub const STATUS_CAMERA_ON: Word = Word { en: "Camera on", tr: "Kamera açık" };
pub const STATUS_MIC_MUTED: Word = Word { en: "Mic muted", tr: "Mikrofon sessiz" };
pub const STATUS_ONE_USE_LEFT: Word = Word { en: "1 use left", tr: "1 kullanım kaldı" };
pub const STATUS_REVOKED: Word = Word { en: "revoked", tr: "iptal edildi" };
pub const STATUS_SCREEN_SHARING: Word = Word { en: "Sharing screen", tr: "Ekran paylaşıyor" };
pub const STATUS_SPEAKING: Word = Word { en: "Speaking", tr: "Konuşuyor" };
pub const STATUS_EDITED: Word = Word { en: "edited", tr: "düzenlendi" };
pub const STATUS_USE_LEFT: Word = Word { en: "1 use left", tr: "1 kullanım kaldı" };
pub const MEMBER_ACTIONS_FOR: Word = Word { en: "Actions for {nickname}", tr: "{nickname} için işlemler" };
pub const MEMBER_MUTE_SELF: Word = Word { en: "Mute myself", tr: "Kendimi sustur" };
pub const MEMBER_UNMUTE_SELF: Word = Word { en: "Unmute myself", tr: "Sesimi aç" };
pub const MEMBER_DEAFEN_SELF: Word = Word { en: "Deafen myself", tr: "Kendimi sağırlaştır" };
pub const MEMBER_UNDEAFEN_SELF: Word = Word { en: "Undeafen myself", tr: "Sesi geri aç" };
pub const MEMBER_CHANGE_NICKNAME: Word = Word { en: "Change nickname", tr: "Takma adı değiştir" };
pub const MEMBER_DISCONNECT: Word = Word { en: "Disconnect from voice", tr: "Ses bağlantısını kes" };
pub const MEMBER_DISCONNECT_TITLE: Word = Word { en: "Disconnect {nickname}?", tr: "{nickname} ses bağlantısı kesilsin mi?" };
pub const MEMBER_DISCONNECT_COPY: Word = Word { en: "This removes the member from voice without changing server membership.", tr: "Bu işlem sunucu üyeliğini değiştirmeden kullanıcıyı ses kanalından çıkarır." };
pub const MEMBER_DISCONNECT_VOICE: Word = Word { en: "Disconnect from voice", tr: "Ses bağlantısını kes" };
pub const MEMBER_KICK: Word = Word { en: "Kick from server", tr: "Sunucudan çıkar" };
pub const MEMBER_KICK_TITLE: Word = Word { en: "Kick {nickname}?", tr: "{nickname} sunucudan çıkarılsın mı?" };
pub const MEMBER_KICK_COPY: Word = Word { en: "The member can return only with a new invite.", tr: "Üye yalnızca yeni bir davetle geri dönebilir." };
pub const MEMBER_BAN: Word = Word { en: "Ban from server", tr: "Sunucudan yasakla" };
pub const MEMBER_BAN_TITLE: Word = Word { en: "Ban {nickname}?", tr: "{nickname} sunucudan yasaklansın mı?" };
pub const MEMBER_BAN_COPY: Word = Word { en: "The member loses access to this server until unbanned.", tr: "Yasak kaldırılana kadar üye bu sunucuya erişemez." };
pub const MEMBER_UNBAN_TITLE: Word = Word { en: "Unban {nickname}?", tr: "{nickname} yasağı kaldırılsın mı?" };
pub const MEMBER_UNBAN_COPY: Word = Word { en: "This restores the member's access to this server.", tr: "Bu işlem üyenin bu sunucuya erişimini geri verir." };
pub const MEMBER_BOT_ROLE: Word = Word { en: "Automated member", tr: "Otomatik üye" };
pub const SERVER_SETTINGS_ROLES: Word = Word { en: "Roles", tr: "Roller" };
pub const SERVER_SETTINGS_INVITES: Word = Word { en: "Invites", tr: "Davetler" };
pub const SERVER_SETTINGS_BANS: Word = Word { en: "Bans", tr: "Yasaklar" };
pub const SERVER_SETTINGS_BANNED_COUNT: Word = Word { en: "{count} banned.", tr: "{count} yasaklı." };
pub const SERVER_SETTINGS_ROLES_COLUMN: Word = Word { en: "Roles", tr: "Roller" };
pub const ROLES_COPY: Word = Word { en: "Members hold @everyone and every role they are given; their permissions add up. A role's place decides only who manages whom.", tr: "Üyeler @everyone rolüne ve kendilerine verilen her role sahiptir; izinleri toplanır. Bir rolün sırası yalnızca kimin kimi yönettiğini belirler." };
pub const ROLES_CREATE: Word = Word { en: "Create role", tr: "Rol oluştur" };
pub const ROLES_NEW_ROLE_NAME: Word = Word { en: "new role", tr: "yeni rol" };
pub const ROLES_MEMBER_COUNT: Word = Word { en: "{count} members", tr: "{count} üye" };
pub const ROLES_MEMBER_COUNT_ONE: Word = Word { en: "1 member", tr: "1 üye" };
pub const ROLES_EDIT: Word = Word { en: "Edit {role}", tr: "{role} rolünü düzenle" };
pub const ROLES_MOVE_UP: Word = Word { en: "Move {role} up", tr: "{role} rolünü yukarı taşı" };
pub const ROLES_MOVE_DOWN: Word = Word { en: "Move {role} down", tr: "{role} rolünü aşağı taşı" };
pub const ROLES_DRAG_HINT: Word = Word { en: "Drag to reorder, or use the arrows.", tr: "Sıralamak için sürükleyin ya da okları kullanın." };
pub const ROLES_BACK: Word = Word { en: "Back to roles", tr: "Rollere dön" };
pub const ROLES_LIST: Word = Word { en: "Roles", tr: "Roller" };
pub const ROLES_TAB_DISPLAY: Word = Word { en: "Display", tr: "Görünüm" };
pub const ROLES_TAB_PERMISSIONS: Word = Word { en: "Permissions", tr: "İzinler" };
pub const ROLES_TAB_MEMBERS: Word = Word { en: "Manage members", tr: "Üyeleri yönet" };
pub const ROLES_NAME: Word = Word { en: "Role name", tr: "Rol adı" };
pub const ROLES_COLOR: Word = Word { en: "Colour", tr: "Renk" };
pub const ROLES_NO_COLOR: Word = Word { en: "No colour", tr: "Renk yok" };
pub const ROLES_COLOR_RED: Word = Word { en: "Red", tr: "Kırmızı" };
pub const ROLES_COLOR_ORANGE: Word = Word { en: "Orange", tr: "Turuncu" };
pub const ROLES_COLOR_GOLD: Word = Word { en: "Gold", tr: "Altın" };
pub const ROLES_COLOR_GREEN: Word = Word { en: "Green", tr: "Yeşil" };
pub const ROLES_COLOR_TEAL: Word = Word { en: "Teal", tr: "Camgöbeği" };
pub const ROLES_COLOR_BLUE: Word = Word { en: "Blue", tr: "Mavi" };
pub const ROLES_COLOR_INDIGO: Word = Word { en: "Indigo", tr: "Çivit" };
pub const ROLES_COLOR_PURPLE: Word = Word { en: "Purple", tr: "Mor" };
pub const ROLES_COLOR_PINK: Word = Word { en: "Pink", tr: "Pembe" };
pub const ROLES_COLOR_GREY: Word = Word { en: "Grey", tr: "Gri" };
pub const ROLES_SEPARATE: Word = Word { en: "Show members separately in the member list", tr: "Üyeleri üye listesinde ayrı göster" };
pub const ROLES_DELETE: Word = Word { en: "Delete role", tr: "Rolü sil" };
pub const ROLES_DELETE_TITLE: Word = Word { en: "Delete {role}?", tr: "{role} silinsin mi?" };
pub const ROLES_DELETE_COPY: Word = Word { en: "Everyone who holds it loses it, and it leaves every channel's access.", tr: "Bu role sahip herkes rolü kaybeder ve rol tüm kanal erişimlerinden çıkarılır." };
pub const ROLES_SEARCH_PERMISSIONS: Word = Word { en: "Search permissions", tr: "İzinlerde ara" };
pub const ROLES_NO_PERMISSION_MATCH: Word = Word { en: "No permission matches.", tr: "Eşleşen izin yok." };
pub const ROLES_CLEAR_PERMISSIONS: Word = Word { en: "Clear permissions", tr: "İzinleri temizle" };
pub const ROLES_ADD_MEMBER: Word = Word { en: "Add member", tr: "Üye ekle" };
pub const ROLES_ADD_MEMBER_CHOOSE: Word = Word { en: "Choose a member", tr: "Bir üye seçin" };
pub const ROLES_REMOVE_MEMBER: Word = Word { en: "Remove {nickname} from this role", tr: "{nickname} kişisini bu rolden çıkar" };
pub const ROLES_NO_MEMBERS: Word = Word { en: "Nobody holds this role yet.", tr: "Bu role henüz kimse sahip değil." };
pub const ROLES_LOCKED_OWNER_ONLY: Word = Word { en: "Only the owner can change this role.", tr: "Bu rolü yalnızca sunucu sahibi değiştirebilir." };
pub const ROLES_LOCKED_BELOW_YOURS: Word = Word { en: "You can only manage roles below yours.", tr: "Yalnızca kendi rolünüzün altındaki rolleri yönetebilirsiniz." };
pub const ROLES_ADMINISTRATOR_OWNER_ONLY: Word = Word { en: "Only the owner can switch Administrator on or off.", tr: "Yönetici iznini yalnızca sunucu sahibi açıp kapatabilir." };
pub const ROLES_NOT_HELD: Word = Word { en: "You can only switch on permissions you hold.", tr: "Yalnızca kendinizde olan izinleri açabilirsiniz." };
pub const ROLES_EVERYONE_NOTE: Word = Word { en: "Every member holds @everyone, so these permissions reach everyone.", tr: "Her üye @everyone rolüne sahiptir; bu izinler herkese ulaşır." };
pub const ROLES_NAME_LENGTH: Word = Word { en: "A role name is 1–32 characters.", tr: "Rol adı 1–32 karakter olmalı." };
pub const ROLES_LIMIT_REACHED: Word = Word { en: "A server can have at most 50 roles.", tr: "Bir sunucuda en fazla 50 rol olabilir." };
pub const ROLES_SAVE_FAILED: Word = Word { en: "The role could not be saved.", tr: "Rol kaydedilemedi." };
pub const PERMISSION_CREATE_INVITES: Word = Word { en: "Create invites", tr: "Davet oluştur" };
pub const PERMISSION_CREATE_INVITES_HINT: Word = Word { en: "Make invite links for new people.", tr: "Yeni kişiler için davet linki oluşturur." };
pub const PERMISSION_MANAGE_CHANNELS: Word = Word { en: "Manage channels", tr: "Kanalları yönet" };
pub const PERMISSION_MANAGE_CHANNELS_HINT: Word = Word { en: "Create, edit, reorder and delete channels and categories, and set channel access.", tr: "Kanal ve kategorileri oluşturur, düzenler, sıralar ve siler; kanal erişimini ayarlar." };
pub const PERMISSION_MANAGE_SERVER: Word = Word { en: "Manage server", tr: "Sunucuyu yönet" };
pub const PERMISSION_MANAGE_SERVER_HINT: Word = Word { en: "Change the server's name, AFK timeout and welcome notice.", tr: "Sunucunun adını, AFK süresini ve hoş geldin bildirimini değiştirir." };
pub const PERMISSION_MANAGE_ROLES: Word = Word { en: "Manage roles", tr: "Rolleri yönet" };
pub const PERMISSION_MANAGE_ROLES_HINT: Word = Word { en: "Create, edit, reorder and delete roles below your own, and give or remove them.", tr: "Kendi rolünüzün altındaki rolleri oluşturur, düzenler, sıralar ve siler; verir ya da alır." };
pub const PERMISSION_MANAGE_MEMBERS: Word = Word { en: "Manage members", tr: "Üyeleri yönet" };
pub const PERMISSION_MANAGE_MEMBERS_HINT: Word = Word { en: "Kick, ban and unban members, and change their nicknames.", tr: "Üyeleri atar, yasaklar, yasağı kaldırır ve takma adlarını değiştirir." };
pub const PERMISSION_VOICE_MODERATION: Word = Word { en: "Voice moderation", tr: "Ses moderasyonu" };
pub const PERMISSION_VOICE_MODERATION_HINT: Word = Word { en: "Mute and deafen members in voice.", tr: "Seste üyeleri susturur ve sağırlaştırır." };
pub const PERMISSION_MOVE_MEMBERS: Word = Word { en: "Move and disconnect members", tr: "Üyeleri taşı ve bağlantısını kes" };
pub const PERMISSION_MOVE_MEMBERS_HINT: Word = Word { en: "Move anyone to another voice channel they can enter, or disconnect them from voice.", tr: "Herkesi girebildiği başka bir ses kanalına taşır veya ses bağlantısını keser." };
pub const PERMISSION_MANAGE_MESSAGES: Word = Word { en: "Manage messages", tr: "Mesajları yönet" };
pub const PERMISSION_MANAGE_MESSAGES_HINT: Word = Word { en: "Pin messages, clear reactions and delete other members' messages.", tr: "Mesajları sabitler, tepkileri temizler ve başkalarının mesajlarını siler." };
pub const PERMISSION_MANAGE_INVITES: Word = Word { en: "Manage invites", tr: "Davetleri yönet" };
pub const PERMISSION_MANAGE_INVITES_HINT: Word = Word { en: "See and revoke every invite, and create invites that never expire.", tr: "Tüm davetleri görür ve iptal eder; süresiz davet oluşturur." };
pub const PERMISSION_VIEW_AUDIT_LOG: Word = Word { en: "View audit log", tr: "Denetim kaydını görüntüle" };
pub const PERMISSION_VIEW_AUDIT_LOG_HINT: Word = Word { en: "See who changed what in the server: channels, roles, members, invites and moderation.", tr: "Sunucuda kimin neyi değiştirdiğini görür: kanallar, roller, üyeler, davetler ve moderasyon." };
pub const SERVER_SETTINGS_AUDIT_LOG: Word = Word { en: "Audit log", tr: "Denetim kaydı" };
pub const AUDIT_LOG_COPY: Word = Word { en: "Every change made to the server, newest first.", tr: "Sunucuda yapılan her değişiklik, en yenisi en üstte." };
pub const AUDIT_LOG_EMPTY: Word = Word { en: "Nothing logged yet", tr: "Henüz kayıt yok" };
pub const AUDIT_LOG_EMPTY_COPY: Word = Word { en: "Changes to channels, roles, members and invites will appear here.", tr: "Kanallar, roller, üyeler ve davetlerdeki değişiklikler burada görünür." };
pub const AUDIT_LOG_EMPTY_FILTERED: Word = Word { en: "No entries match these filters.", tr: "Bu filtrelere uyan kayıt yok." };
pub const AUDIT_LOG_FILTER_MEMBER: Word = Word { en: "Filter by member", tr: "Üyeye göre filtrele" };
pub const AUDIT_LOG_FILTER_ACTION: Word = Word { en: "Filter by action", tr: "İşleme göre filtrele" };
pub const AUDIT_LOG_ALL_MEMBERS: Word = Word { en: "All members", tr: "Tüm üyeler" };
pub const AUDIT_LOG_ALL_ACTIONS: Word = Word { en: "All actions", tr: "Tüm işlemler" };
pub const AUDIT_LOG_LOAD_MORE: Word = Word { en: "Load more", tr: "Daha fazla yükle" };
pub const AUDIT_LOG_LOAD_FAILED: Word = Word { en: "The audit log could not be loaded.", tr: "Denetim kaydı yüklenemedi." };
pub const AUDIT_SOMEONE: Word = Word { en: "Someone", tr: "Biri" };
pub const AUDIT_PRIVATE_CHANNEL: Word = Word { en: "a private channel", tr: "özel bir kanal" };
pub const AUDIT_A_CHANNEL: Word = Word { en: "a channel", tr: "bir kanal" };
pub const AUDIT_AFK_NEVER: Word = Word { en: "never", tr: "hiçbir zaman" };
pub const AUDIT_MINUTES: Word = Word { en: "{count} min", tr: "{count} dk" };
pub const AUDIT_NICKNAME_RESET: Word = Word { en: "their account name", tr: "hesap adı" };
pub const AUDIT_CHANGE_NAME: Word = Word { en: "Name was {name}", tr: "Önceki adı {name}" };
pub const AUDIT_CHANGE_COLOR: Word = Word { en: "Colour changed", tr: "Renk değişti" };
pub const AUDIT_CHANGE_SEPARATE: Word = Word { en: "Member list grouping changed", tr: "Üye listesinde gruplama değişti" };
pub const AUDIT_PERMISSIONS_ADDED: Word = Word { en: "Permissions added: {list}", tr: "Eklenen izinler: {list}" };
pub const AUDIT_PERMISSIONS_REMOVED: Word = Word { en: "Permissions removed: {list}", tr: "Kaldırılan izinler: {list}" };
pub const AUDIT_SERVER_CREATED: Word = Word { en: "{actor} created the server", tr: "{actor} sunucuyu oluşturdu" };
pub const AUDIT_SERVER_RENAMED: Word = Word { en: "{actor} renamed the server to {name}", tr: "{actor} sunucunun adını {name} yaptı" };
pub const AUDIT_SERVER_RENAMED_FROM: Word = Word { en: "{actor} renamed the server from {previousName} to {name}", tr: "{actor} sunucunun adını {previousName} yerine {name} yaptı" };
pub const AUDIT_SERVER_AFK_CHANGED: Word = Word { en: "{actor} set the AFK timeout to {name}", tr: "{actor} AFK süresini {name} olarak ayarladı" };
pub const AUDIT_SERVER_WELCOME_CHANGED: Word = Word { en: "{actor} changed the welcome notices", tr: "{actor} karşılama bildirimlerini değiştirdi" };
pub const AUDIT_SERVER_WELCOME_ON: Word = Word { en: "{actor} turned welcome notices on", tr: "{actor} karşılama bildirimlerini açtı" };
pub const AUDIT_SERVER_WELCOME_OFF: Word = Word { en: "{actor} turned welcome notices off", tr: "{actor} karşılama bildirimlerini kapattı" };
pub const AUDIT_ROOM_CREATED: Word = Word { en: "{actor} created the channel {room}", tr: "{actor} {room} kanalını oluşturdu" };
pub const AUDIT_ROOM_RENAMED: Word = Word { en: "{actor} renamed a channel to {room}", tr: "{actor} bir kanalın adını {room} yaptı" };
pub const AUDIT_ROOM_RENAMED_FROM: Word = Word { en: "{actor} renamed {previousRoom} to {room}", tr: "{actor} {previousRoom} kanalının adını {room} yaptı" };
pub const AUDIT_ROOM_ACCESS_CHANGED: Word = Word { en: "{actor} changed who can access {room}", tr: "{actor} {room} kanalına kimlerin erişebileceğini değiştirdi" };
pub const AUDIT_ROOM_MADE_PRIVATE: Word = Word { en: "{actor} made {room} private", tr: "{actor} {room} kanalını özel yaptı" };
pub const AUDIT_ROOM_MADE_PUBLIC: Word = Word { en: "{actor} made {room} public", tr: "{actor} {room} kanalını herkese açtı" };
pub const AUDIT_ROOM_DELETED: Word = Word { en: "{actor} deleted the channel {room}", tr: "{actor} {room} kanalını sildi" };
pub const AUDIT_CATEGORY_CREATED: Word = Word { en: "{actor} created the category {name}", tr: "{actor} {name} kategorisini oluşturdu" };
pub const AUDIT_CATEGORY_RENAMED: Word = Word { en: "{actor} renamed a category to {name}", tr: "{actor} bir kategorinin adını {name} yaptı" };
pub const AUDIT_CATEGORY_RENAMED_FROM: Word = Word { en: "{actor} renamed the category {previousName} to {name}", tr: "{actor} {previousName} kategorisinin adını {name} yaptı" };
pub const AUDIT_CATEGORY_DELETED: Word = Word { en: "{actor} deleted the category {name}", tr: "{actor} {name} kategorisini sildi" };
pub const AUDIT_ROLE_CREATED: Word = Word { en: "{actor} created the role {name}", tr: "{actor} {name} rolünü oluşturdu" };
pub const AUDIT_ROLE_UPDATED: Word = Word { en: "{actor} updated the role {name}", tr: "{actor} {name} rolünü güncelledi" };
pub const AUDIT_ROLE_REORDERED: Word = Word { en: "{actor} reordered the roles", tr: "{actor} rollerin sırasını değiştirdi" };
pub const AUDIT_ROLE_DELETED: Word = Word { en: "{actor} deleted the role {name}", tr: "{actor} {name} rolünü sildi" };
pub const AUDIT_ROLE_GIVEN: Word = Word { en: "{actor} gave {target} the role {name}", tr: "{actor}, {target} kişisine {name} rolünü verdi" };
pub const AUDIT_ROLE_REMOVED: Word = Word { en: "{actor} removed the role {name} from {target}", tr: "{actor}, {target} kişisinden {name} rolünü aldı" };
pub const AUDIT_NICKNAME_CHANGED: Word = Word { en: "{actor} changed the nickname of {target} to {name}", tr: "{actor}, {target} kişisinin takma adını {name} yaptı" };
pub const AUDIT_NICKNAME_CHANGED_OWN: Word = Word { en: "{actor} changed their nickname to {name}", tr: "{actor} takma adını {name} yaptı" };
pub const AUDIT_MEMBER_KICKED: Word = Word { en: "{actor} kicked {target}", tr: "{actor}, {target} kişisini sunucudan çıkardı" };
pub const AUDIT_MEMBER_BANNED: Word = Word { en: "{actor} banned {target}", tr: "{actor}, {target} kişisini yasakladı" };
pub const AUDIT_MEMBER_UNBANNED: Word = Word { en: "{actor} unbanned {target}", tr: "{actor}, {target} kişisinin yasağını kaldırdı" };
pub const AUDIT_VOICE_MODERATED: Word = Word { en: "{actor} changed the voice moderation of {target}", tr: "{actor}, {target} kişisinin ses moderasyonunu değiştirdi" };
pub const AUDIT_VOICE_MODERATION_ON: Word = Word { en: "{actor} server-muted or deafened {target}", tr: "{actor}, {target} kişisini sunucuda susturdu veya sağırlaştırdı" };
pub const AUDIT_VOICE_MODERATION_OFF: Word = Word { en: "{actor} lifted the voice moderation of {target}", tr: "{actor}, {target} kişisinin ses moderasyonunu kaldırdı" };
pub const AUDIT_VOICE_DISCONNECTED: Word = Word { en: "{actor} disconnected {target} from {room}", tr: "{actor}, {target} kişisinin {room} bağlantısını kesti" };
pub const AUDIT_VOICE_MOVED: Word = Word { en: "{actor} moved {target} to {room}", tr: "{actor}, {target} kişisini {room} kanalına taşıdı" };
pub const AUDIT_MESSAGE_DELETED: Word = Word { en: "{actor} deleted a message by {target} in {room}", tr: "{actor}, {room} kanalında {target} kişisinin bir mesajını sildi" };
pub const AUDIT_MESSAGE_PINNED: Word = Word { en: "{actor} pinned a message by {target} in {room}", tr: "{actor}, {room} kanalında {target} kişisinin bir mesajını sabitledi" };
pub const AUDIT_MESSAGE_UNPINNED: Word = Word { en: "{actor} unpinned a message by {target} in {room}", tr: "{actor}, {room} kanalında {target} kişisinin bir mesajının sabitlemesini kaldırdı" };
pub const AUDIT_INVITE_CREATED: Word = Word { en: "{actor} created the invite {invite}", tr: "{actor} {invite} davetini oluşturdu" };
pub const AUDIT_INVITE_USED: Word = Word { en: "{actor} joined with {target}'s invite {invite}", tr: "{actor}, {target} tarafından oluşturulan {invite} davetiyle katıldı" };
pub const AUDIT_INVITE_REVOKED: Word = Word { en: "{actor} revoked the invite {invite}", tr: "{actor} {invite} davetini iptal etti" };
pub const AUDIT_BOT_CREATED: Word = Word { en: "{actor} added the bot {target}", tr: "{actor} {target} botunu ekledi" };
pub const AUDIT_FILTER_SERVER_CREATED: Word = Word { en: "Server created", tr: "Sunucu oluşturuldu" };
pub const AUDIT_FILTER_SERVER_RENAMED: Word = Word { en: "Server renamed", tr: "Sunucu adı değişti" };
pub const AUDIT_FILTER_SERVER_AFK_CHANGED: Word = Word { en: "AFK timeout changed", tr: "AFK süresi değişti" };
pub const AUDIT_FILTER_SERVER_WELCOME_CHANGED: Word = Word { en: "Welcome notices changed", tr: "Karşılama bildirimleri değişti" };
pub const AUDIT_FILTER_ROOM_CREATED: Word = Word { en: "Channel created", tr: "Kanal oluşturuldu" };
pub const AUDIT_FILTER_ROOM_RENAMED: Word = Word { en: "Channel renamed", tr: "Kanal adı değişti" };
pub const AUDIT_FILTER_ROOM_ACCESS_CHANGED: Word = Word { en: "Channel access changed", tr: "Kanal erişimi değişti" };
pub const AUDIT_FILTER_ROOM_DELETED: Word = Word { en: "Channel deleted", tr: "Kanal silindi" };
pub const AUDIT_FILTER_CATEGORY_CREATED: Word = Word { en: "Category created", tr: "Kategori oluşturuldu" };
pub const AUDIT_FILTER_CATEGORY_RENAMED: Word = Word { en: "Category renamed", tr: "Kategori adı değişti" };
pub const AUDIT_FILTER_CATEGORY_DELETED: Word = Word { en: "Category deleted", tr: "Kategori silindi" };
pub const AUDIT_FILTER_ROLE_CREATED: Word = Word { en: "Role created", tr: "Rol oluşturuldu" };
pub const AUDIT_FILTER_ROLE_UPDATED: Word = Word { en: "Role updated", tr: "Rol güncellendi" };
pub const AUDIT_FILTER_ROLE_REORDERED: Word = Word { en: "Roles reordered", tr: "Roller yeniden sıralandı" };
pub const AUDIT_FILTER_ROLE_DELETED: Word = Word { en: "Role deleted", tr: "Rol silindi" };
pub const AUDIT_FILTER_ROLE_GIVEN: Word = Word { en: "Role given", tr: "Rol verildi" };
pub const AUDIT_FILTER_ROLE_REMOVED: Word = Word { en: "Role removed", tr: "Rol alındı" };
pub const AUDIT_FILTER_NICKNAME_CHANGED: Word = Word { en: "Nickname changed", tr: "Takma ad değişti" };
pub const AUDIT_FILTER_MEMBER_KICKED: Word = Word { en: "Member kicked", tr: "Üye çıkarıldı" };
pub const AUDIT_FILTER_MEMBER_BANNED: Word = Word { en: "Member banned", tr: "Üye yasaklandı" };
pub const AUDIT_FILTER_MEMBER_UNBANNED: Word = Word { en: "Member unbanned", tr: "Yasak kaldırıldı" };
pub const AUDIT_FILTER_VOICE_MODERATED: Word = Word { en: "Voice moderation", tr: "Ses moderasyonu" };
pub const AUDIT_FILTER_VOICE_DISCONNECTED: Word = Word { en: "Disconnected from voice", tr: "Sesten çıkarıldı" };
pub const AUDIT_FILTER_VOICE_MOVED: Word = Word { en: "Moved in voice", tr: "Seste taşındı" };
pub const AUDIT_FILTER_MESSAGE_DELETED: Word = Word { en: "Message deleted", tr: "Mesaj silindi" };
pub const AUDIT_FILTER_MESSAGE_PINNED: Word = Word { en: "Message pinned", tr: "Mesaj sabitlendi" };
pub const AUDIT_FILTER_MESSAGE_UNPINNED: Word = Word { en: "Message unpinned", tr: "Mesaj sabitlemesi kaldırıldı" };
pub const AUDIT_FILTER_INVITE_CREATED: Word = Word { en: "Invite created", tr: "Davet oluşturuldu" };
pub const AUDIT_FILTER_INVITE_USED: Word = Word { en: "Joined with an invite", tr: "Davetle katıldı" };
pub const AUDIT_FILTER_INVITE_REVOKED: Word = Word { en: "Invite revoked", tr: "Davet iptal edildi" };
pub const AUDIT_FILTER_BOT_CREATED: Word = Word { en: "Bot added", tr: "Bot eklendi" };
pub const PERMISSION_ADMINISTRATOR: Word = Word { en: "Administrator", tr: "Yönetici" };
pub const PERMISSION_ADMINISTRATOR_HINT: Word = Word { en: "Every permission above, and every private channel.", tr: "Yukarıdaki tüm izinler ve tüm özel kanallar." };
pub const SERVER_SETTINGS_TITLE: Word = Word { en: "Server settings", tr: "Sunucu ayarları" };
pub const SERVER_SETTINGS_TITLE_FOR: Word = Word { en: "Server settings for {server}", tr: "{server} sunucu ayarları" };
pub const SERVER_SETTINGS_OVERVIEW: Word = Word { en: "Overview", tr: "Genel bakış" };
pub const SERVER_SETTINGS_MEMBERS: Word = Word { en: "Members", tr: "Üyeler" };
pub const SERVER_SETTINGS_ACCESS_LINKS: Word = Word { en: "Access links", tr: "Erişim linkleri" };
pub const SERVER_SETTINGS_DELETE_SERVER: Word = Word { en: "Delete server", tr: "Sunucuyu sil" };
pub const SERVER_SETTINGS_UNSAVED_BLOCKED: Word = Word { en: "Save or reset your changes before leaving this page.", tr: "Bu sayfadan çıkmadan önce değişikliklerini kaydet veya sıfırla." };
pub const SERVER_SETTINGS_OWNER_HEADING: Word = Word { en: "Owner only", tr: "Yalnızca sahip" };
pub const SERVER_SETTINGS_BACK: Word = Word { en: "Back to sections", tr: "Bölümlere dön" };
pub const SERVER_SETTINGS_MEMBER_COUNTS: Word = Word { en: "{members} members, {banned} banned.", tr: "{members} üye, {banned} yasaklı." };
pub const SERVER_SETTINGS_ACTIVE_INVITES: Word = Word { en: "{count} active.", tr: "{count} aktif." };
pub const SERVER_SETTINGS_ACCESS_LINKS_COPY: Word = Word { en: "A one-time link that signs a member back in to their own account. It lasts 15 minutes.", tr: "Bir üyeyi kendi hesabına yeniden giriş yaptıran tek kullanımlık link. 15 dakika geçerlidir." };
pub const SERVER_SETTINGS_ACCESS_LINKS_EMPTY: Word = Word { en: "No member can be given an access link right now.", tr: "Şu anda erişim linki verilebilecek bir üye yok." };
pub const SERVER_SETTINGS_ACCESS_LINK_FOR: Word = Word { en: "Create an access link for {nickname}", tr: "{nickname} için erişim linki oluştur" };
pub const SERVER_MENU_LABEL: Word = Word { en: "{server} menu", tr: "{server} menüsü" };
pub const SERVER_MENU_INVITE: Word = Word { en: "Invite people", tr: "Kişi davet et" };
pub const SERVER_MENU_CREATE_CHANNEL: Word = Word { en: "Create channel", tr: "Kanal oluştur" };
pub const SERVER_MENU_CREATE_CATEGORY: Word = Word { en: "Create category", tr: "Kategori oluştur" };
pub const OWNER_INSTALLATION_OVERVIEW: Word = Word { en: "Overview", tr: "Genel bakış" };
pub const OWNER_INSTALLATION_COPY: Word = Word { en: "One server's own settings are in Server settings, opened from its name.", tr: "Bir sunucunun kendi ayarları, adından açılan Sunucu ayarları'ndadır." };
pub const MEMBER_ROLES: Word = Word { en: "Roles", tr: "Roller" };
pub const MEMBER_ROLE_GROUP: Word = Word { en: "{role} — {count}", tr: "{role} — {count}" };
pub const MEMBER_ROLES_FOR: Word = Word { en: "Roles for {nickname}", tr: "{nickname} için roller" };
pub const ROLE_EVERYONE: Word = Word { en: "@everyone", tr: "@everyone" };
pub const ROLE_ADMIN: Word = Word { en: "Admin", tr: "Admin" };
pub const ROLE_RECRUITER: Word = Word { en: "Recruiter", tr: "Davetçi" };
pub const ROLE_LOCK_EVERYONE: Word = Word { en: "Everyone has this role", tr: "Herkes bu role sahip" };
pub const ROLE_LOCK_OWNER_ONLY: Word = Word { en: "Only the owner can give this role", tr: "Bu rolü yalnızca sunucu sahibi verebilir" };
pub const ROLE_LOCK_BELOW_YOURS: Word = Word { en: "You can only manage roles below yours", tr: "Yalnızca kendi rolünüzün altındaki rolleri yönetebilirsiniz" };
pub const MEMBER_NICKNAME_LABEL: Word = Word { en: "Nickname", tr: "Takma ad" };
pub const MEMBER_NICKNAME_UPDATED: Word = Word { en: "Nickname updated.", tr: "Takma ad güncellendi." };
pub const MEMBER_NICKNAME_UPDATE_FAILED: Word = Word { en: "Nickname could not be updated.", tr: "Takma ad güncellenemedi." };
pub const MEMBER_NICKNAME_LENGTH: Word = Word { en: "Use between 2 and 32 characters.", tr: "2 ile 32 karakter arasında kullanın." };
pub const MEMBER_SERVER_OWNER: Word = Word { en: "Server owner", tr: "Sunucu sahibi" };
pub const MEMBER_OWNER_MUTE: Word = Word { en: "Server mute", tr: "Sunucuda sustur" };
pub const MEMBER_OWNER_UNMUTE: Word = Word { en: "Remove server mute", tr: "Sunucu susturmasını kaldır" };
pub const MEMBER_OWNER_DEAFEN: Word = Word { en: "Server deafen", tr: "Sunucuda sağırlaştır" };
pub const MEMBER_OWNER_UNDEAFEN: Word = Word { en: "Remove server deafen", tr: "Sunucu sağırlaştırmasını kaldır" };
pub const MEMBER_OWNER_MUTED: Word = Word { en: "Muted by a moderator", tr: "Bir moderatör tarafından susturuldu" };
pub const MEMBER_OWNER_DEAFENED: Word = Word { en: "Deafened by a moderator", tr: "Bir moderatör tarafından sağırlaştırıldı" };
pub const VOICE_MEMBER_VOLUME: Word = Word { en: "{nickname} volume", tr: "{nickname} ses seviyesi" };
pub const VOICE_MOVE_TITLE: Word = Word { en: "Switch voice rooms?", tr: "Ses kanalı değiştirilsin mi?" };
pub const VOICE_MOVE_COPY: Word = Word { en: "You are in {current}. Join {target} instead?", tr: "Şu anda {current} kanalındasın. {target} kanalına geçmek istiyor musun?" };
pub const VOICE_MOVE_CONFIRM: Word = Word { en: "Switch room", tr: "Kanala geç" };
pub const VOICE_LIVE_READY: Word = Word { en: "{nickname} is live", tr: "{nickname} canlı yayında" };
pub const VOICE_LIVE_READY_COPY: Word = Word { en: "Joining the voice channel with your microphone on and opening the stream.", tr: "Mikrofon açık şekilde ses kanalına bağlanılıyor ve yayın açılıyor." };
pub const VOICE_WATCH_STREAM: Word = Word { en: "Watch stream", tr: "Yayını izle" };
pub const VOICE_CALL_UNDER_MINUTE: Word = Word { en: "Call running, under a minute", tr: "Görüşme sürüyor, bir dakikadan az" };
pub const VOICE_CALL_ONE_MINUTE: Word = Word { en: "Call running, 1 minute", tr: "Görüşme sürüyor, 1 dakika" };
pub const VOICE_CALL_MINUTES: Word = Word { en: "Call running, {count} minutes", tr: "Görüşme sürüyor, {count} dakika" };
pub const VOICE_UNWATCH_STREAM: Word = Word { en: "Stop watching", tr: "Yayını izlemeyi bırak" };
pub const VOICE_STREAM_OPTIONS: Word = Word { en: "Stream options — {nickname}", tr: "Yayın seçenekleri — {nickname}" };
pub const VOICE_UNWATCH_FAILED: Word = Word { en: "Playback stopped, but the subscription could not be removed. Try Stop watching again or leave voice.", tr: "Oynatma durdu ancak abonelik kaldırılamadı. İzlemeyi bırakmayı tekrar deneyin veya ses kanalından ayrılın." };
pub const VOICE_QUALITY_SAVE_FAILED: Word = Word { en: "The voice report could not be saved. Please try again.", tr: "Ses raporu kaydedilemedi. Lütfen tekrar deneyin." };
pub const VOICE_WATCH_USER_STREAM: Word = Word { en: "Watch {nickname}'s stream", tr: "{nickname} kullanıcısının yayınını izle" };
pub const VOICE_ADD_TO_STAGE: Word = Word { en: "Add {nickname} to stage", tr: "{nickname} sahneye ekle" };
pub const VOICE_CHOOSE_SOURCE: Word = Word { en: "Choose a camera or screen to watch", tr: "İzlemek için bir kamera veya ekran seç" };
pub const VOICE_CHOOSE_SOURCE_COPY: Word = Word { en: "Watching is opt-in, so unselected video stays off your connection.", tr: "İzleme isteğe bağlıdır; seçmediğin görüntü bağlantına gelmez." };
pub const VOICE_CONNECTING: Word = Word { en: "Connecting…", tr: "Bağlanıyor…" };
pub const VOICE_RECONNECTING: Word = Word { en: "Reconnecting…", tr: "Yeniden bağlanıyor…" };
pub const VOICE_RETRY: Word = Word { en: "Connection failed — select to retry", tr: "Bağlantı kurulamadı — yeniden denemek için seç" };
pub const VOICE_REMOVE_FROM_STAGE: Word = Word { en: "Remove {nickname} from stage", tr: "{nickname} sahneden kaldır" };
pub const VOICE_SOURCE_UNAVAILABLE: Word = Word { en: "That source is no longer available.", tr: "Bu kaynak artık kullanılamıyor." };
pub const VOICE_SOURCES: Word = Word { en: "Live sources", tr: "Canlı kaynaklar" };
pub const VOICE_SOURCES_COPY: Word = Word { en: "Watch replaces the stage. The eye adds another source.", tr: "İzle sahneyi değiştirir. Göz ikinci kaynağı ekler." };
pub const VOICE_STAGE: Word = Word { en: "Stage", tr: "Sahne" };
pub const VOICE_SCREEN_VOLUME: Word = Word { en: "Stream volume", tr: "Yayın sesi" };
pub const MUSIC_TITLE: Word = Word { en: "Music", tr: "Müzik" };
pub const MUSIC_INPUT_LABEL: Word = Word { en: "Track name or YouTube link", tr: "Parça adı ya da YouTube bağlantısı" };
pub const MUSIC_INPUT_PLACEHOLDER: Word = Word { en: "Type a name, or paste a link", tr: "Bir ad yaz ya da bağlantı yapıştır" };
pub const MUSIC_ADD: Word = Word { en: "Add", tr: "Ekle" };
pub const MUSIC_PLAY: Word = Word { en: "Play", tr: "Çal" };
pub const MUSIC_PAUSE: Word = Word { en: "Pause", tr: "Duraklat" };
pub const MUSIC_SKIP: Word = Word { en: "Skip", tr: "Geç" };
pub const MUSIC_REMOVE: Word = Word { en: "Remove", tr: "Çıkar" };
pub const MUSIC_REMOVE_TRACK: Word = Word { en: "Remove {title} from the queue", tr: "{title} parçasını sıradan çıkar" };
pub const MUSIC_LEAVE: Word = Word { en: "Send away", tr: "Kanaldan çıkar" };
pub const MUSIC_MUTED: Word = Word { en: "A moderator muted the bot, so nobody in this channel can hear it.", tr: "Bir yönetici botu susturdu, bu kanalda kimse duyamıyor." };
pub const MUSIC_SUMMONING: Word = Word { en: "Asking the Music bot…", tr: "Müzik botuna soruluyor…" };
pub const MUSIC_QUEUED: Word = Word { en: "{title} ({length}) added to the queue", tr: "{title} ({length}) sıraya eklendi" };
pub const MUSIC_RESULTS: Word = Word { en: "Results", tr: "Sonuçlar" };
pub const MUSIC_RESULTS_FOUND: Word = Word { en: "Choose one to add it to the queue.", tr: "Sıraya eklemek için birini seç." };
pub const MUSIC_RESULTS_EMPTY: Word = Word { en: "Nothing matched that. Try another name, or paste a link.", tr: "Bununla eşleşen bir şey bulunamadı. Başka bir ad dene ya da bağlantı yapıştır." };
pub const MUSIC_CHOOSE_RESULT: Word = Word { en: "Add {title} ({length}) by {channel} to the queue", tr: "{channel} kanalından {title} ({length}) parçasını sıraya ekle" };
pub const MUSIC_CHOOSE_RESULT_UNKNOWN: Word = Word { en: "Add {title} ({length}) to the queue", tr: "{title} ({length}) parçasını sıraya ekle" };
pub const MUSIC_CHOOSE_CLOSEST: Word = Word { en: "Closest result. {choice}", tr: "En yakın sonuç. {choice}" };
pub const MUSIC_CLOSEST: Word = Word { en: "Closest result", tr: "En yakın sonuç" };
pub const MUSIC_QUEUE: Word = Word { en: "Queue", tr: "Sıra" };
pub const MUSIC_QUEUE_EMPTY: Word = Word { en: "Nothing queued yet.", tr: "Sırada henüz bir şey yok." };
pub const MUSIC_WIDGET_HINT: Word = Word { en: "Add a track to listen together.", tr: "Birlikte dinlemek için bir parça ekle." };
pub const MUSIC_NOW_PLAYING: Word = Word { en: "Now playing", tr: "Şimdi çalıyor" };
pub const MUSIC_PAUSED_TRACK: Word = Word { en: "Paused", tr: "Duraklatıldı" };
pub const MUSIC_UP_NEXT: Word = Word { en: "Up next", tr: "Sıradaki" };
pub const MUSIC_QUEUE_POSITION: Word = Word { en: "#{position} in the queue", tr: "Sırada {position}." };
pub const MUSIC_REQUESTED_BY: Word = Word { en: "Added by {nickname}", tr: "Ekleyen: {nickname}" };
pub const MUSIC_REQUESTER_UNKNOWN: Word = Word { en: "someone who left", tr: "kanaldan ayrılan biri" };
pub const MUSIC_LOG: Word = Word { en: "Set log", tr: "Set kaydı" };
pub const MUSIC_LOG_ADDED: Word = Word { en: "{nickname} added {title}", tr: "{nickname}, {title} parçasını ekledi" };
pub const MUSIC_LOG_SKIPPED: Word = Word { en: "{nickname} skipped {title}", tr: "{nickname}, {title} parçasını geçti" };
pub const MUSIC_LOG_REMOVED: Word = Word { en: "{nickname} removed {title}", tr: "{nickname}, {title} parçasını çıkardı" };
pub const MUSIC_LOG_PAUSED: Word = Word { en: "{nickname} paused the music", tr: "{nickname} müziği duraklattı" };
pub const MUSIC_LOG_RESUMED: Word = Word { en: "{nickname} resumed the music", tr: "{nickname} müziği sürdürdü" };
pub const MUSIC_LOG_FAILED_UNAVAILABLE: Word = Word { en: "Skipped {title} — that video will not play", tr: "{title} geçildi — bu video çalınamıyor" };
pub const MUSIC_LOG_FAILED_SOURCE: Word = Word { en: "Skipped {title} — YouTube is refusing the Music bot right now", tr: "{title} geçildi — YouTube şu anda Müzik botunu geri çeviriyor" };
pub const MUSIC_LOG_FAILED_BOT: Word = Word { en: "Skipped {title} — the Music bot could not play it", tr: "{title} geçildi — Müzik botu bunu çalamadı" };
pub const MUSIC_LOG_TRACK_UNKNOWN: Word = Word { en: "a track", tr: "bir parça" };
pub const MUSIC_ERROR_QUEUE_FULL: Word = Word { en: "The queue is full. Wait for a few tracks to play before adding another.", tr: "Sıra dolu. Başka bir parça eklemeden önce birkaçının çalmasını bekle." };
pub const MUSIC_ERROR_OFFLINE: Word = Word { en: "The Music bot is not running. Ask whoever hosts this server to start it.", tr: "Müzik botu çalışmıyor. Sunucuyu barındıran kişiden başlatmasını iste." };
pub const MUSIC_ERROR_MISSING: Word = Word { en: "This server has no Music bot.", tr: "Bu sunucuda Müzik botu yok." };
pub const MUSIC_ERROR_AFK: Word = Word { en: "The Music bot cannot play in the AFK channel.", tr: "Müzik botu AFK kanalında çalamaz." };
pub const MUSIC_ERROR_NOT_IN_ROOM: Word = Word { en: "Join this voice channel before asking for music.", tr: "Müzik istemeden önce bu ses kanalına katıl." };
pub const MUSIC_ERROR_ROOM: Word = Word { en: "That channel is no longer available.", tr: "Bu kanal artık kullanılamıyor." };
pub const MUSIC_ERROR_LINK: Word = Word { en: "That link is not a YouTube video. Playlists and other sites are not supported yet — type a name instead to search for one.", tr: "Bu bağlantı bir YouTube videosu değil. Çalma listeleri ve diğer siteler henüz desteklenmiyor — bunun yerine aramak için bir ad yaz." };
pub const MUSIC_ERROR_UNAVAILABLE: Word = Word { en: "That video will not play. It may be private, deleted, age-restricted, or blocked here.", tr: "Bu video çalınamıyor. Gizli, silinmiş, yaş sınırlı ya da burada engellenmiş olabilir." };
pub const MUSIC_ERROR_LIVE: Word = Word { en: "That is a live stream, and it has no end. Pick a video instead.", tr: "Bu bir canlı yayın ve sonu yok. Bunun yerine bir video seç." };
pub const MUSIC_ERROR_TOO_LONG: Word = Word { en: "That video is longer than two hours, which is more than the bot can play.", tr: "Bu video iki saatten uzun; botun çalabileceğinden fazla." };
pub const MUSIC_ERROR_SOURCE: Word = Word { en: "YouTube is refusing the Music bot right now. Try again in a few minutes.", tr: "YouTube şu anda Müzik botunu geri çeviriyor. Birkaç dakika sonra tekrar dene." };
pub const MUSIC_ERROR_TIMEOUT: Word = Word { en: "The Music bot did not answer in time. Try again.", tr: "Müzik botu zamanında yanıt vermedi. Tekrar dene." };
pub const MUSIC_ERROR_BOT: Word = Word { en: "The Music bot could not play that. Whoever hosts this server can check its logs.", tr: "Müzik botu bunu çalamadı. Sunucuyu barındıran kişi kayıtlarına bakabilir." };
pub const VOICE_WATCH: Word = Word { en: "Watch", tr: "İzle" };
pub const AUDIO_TITLE: Word = Word { en: "Audio settings", tr: "Ses ayarları" };
pub const AUDIO_MICROPHONE: Word = Word { en: "Microphone", tr: "Mikrofon" };
pub const AUDIO_OUTPUT: Word = Word { en: "Audio output", tr: "Ses çıkışı" };
pub const AUDIO_SYSTEM_DEFAULT: Word = Word { en: "System default", tr: "Sistem varsayılanı" };
pub const AUDIO_INPUT_UNAVAILABLE: Word = Word { en: "Selected microphone temporarily unavailable", tr: "Seçili mikrofon geçici olarak kullanılamıyor" };
pub const AUDIO_BROWSER_CONTROLLED: Word = Word { en: "System default (browser controlled)", tr: "Sistem varsayılanı (tarayıcı yönetiyor)" };
pub const AUDIO_ENABLE_PLAYBACK: Word = Word { en: "Enable audio", tr: "Sesi etkinleştir" };
pub const AUDIO_PLAYBACK_BLOCKED: Word = Word { en: "The browser paused incoming audio.", tr: "Tarayıcı gelen sesi duraklattı." };
pub const AUDIO_REFRESH: Word = Word { en: "Refresh devices", tr: "Cihazları yenile" };
pub const AUDIO_UNAVAILABLE: Word = Word { en: "The selected device is unavailable.", tr: "Seçilen cihaz kullanılamıyor." };
pub const AUDIO_INPUT_VOLUME: Word = Word { en: "Input level", tr: "Giriş seviyesi" };
pub const AUDIO_OUTPUT_VOLUME: Word = Word { en: "General output level", tr: "Genel çıkış seviyesi" };
pub const AUDIO_NOISE_SUPPRESSION: Word = Word { en: "Noise suppression", tr: "Gürültü engelleme" };
pub const AUDIO_NOISE_SUPPRESSION_HINT: Word = Word { en: "Optional extra filtering by Voxly, on top of your browser's built-in suppression. Turning it off keeps the browser filter on.", tr: "Tarayıcının yerleşik engellemesine ek, isteğe bağlı Voxly süzmesi. Kapatmak tarayıcı filtresini açık bırakır." };
pub const AUDIO_NOISE_SUPPRESSION_UNSUPPORTED: Word = Word { en: "This browser cannot process microphone audio.", tr: "Bu tarayıcı mikrofon sesini işleyemiyor." };
pub const AUDIO_NOTIFICATION_SOUNDS: Word = Word { en: "Notification sounds", tr: "Bildirim sesleri" };
pub const AUDIO_NOTIFICATION_SOUNDS_HINT: Word = Word { en: "Short cues for voice rooms, new messages, and connection changes.", tr: "Ses odaları, yeni mesajlar ve bağlantı değişiklikleri için kısa uyarılar." };
pub const AUDIO_NOTIFICATION_VOLUME: Word = Word { en: "Notification level", tr: "Bildirim seviyesi" };
pub const AUDIO_NOTIFICATION_VOICE: Word = Word { en: "Voice room cues", tr: "Ses odası uyarıları" };
pub const AUDIO_NOTIFICATION_MESSAGE: Word = Word { en: "Message cues", tr: "Mesaj uyarıları" };
pub const AUDIO_NOTIFICATION_CONNECTION: Word = Word { en: "Connection cues", tr: "Bağlantı uyarıları" };
pub const AUDIO_START_TEST: Word = Word { en: "Listen to microphone", tr: "Mikrofonu dinle" };
pub const AUDIO_STOP_TEST: Word = Word { en: "Stop listening", tr: "Dinlemeyi durdur" };
pub const AUDIO_TEST_HINT: Word = Word { en: "Use headphones to prevent feedback.", tr: "Geri beslemeyi önlemek için kulaklık kullanın." };
pub const AUDIO_TEST_PERMISSION: Word = Word { en: "Microphone permission is required for the test.", tr: "Mikrofon testi için mikrofon izni gerekiyor." };
pub const DESKTOP_NOTIFICATIONS_DELIVERY: Word = Word { en: "Delivery", tr: "Gösterim" };
pub const DESKTOP_NOTIFICATIONS_WINDOWS_DELIVERY: Word = Word { en: "Windows notifications", tr: "Windows bildirimleri" };
pub const DESKTOP_NOTIFICATIONS_COMPATIBILITY_DELIVERY: Word = Word { en: "Compatibility (WebView2)", tr: "Uyumluluk (WebView2)" };
pub const DESKTOP_NOTIFICATIONS_TITLE: Word = Word { en: "Desktop notifications", tr: "Masaüstü bildirimleri" };
pub const DESKTOP_NOTIFICATIONS_ENABLE: Word = Word { en: "Enable desktop notifications", tr: "Masaüstü bildirimlerini etkinleştir" };
pub const DESKTOP_NOTIFICATIONS_HINT: Word = Word { en: "Show alerts when Voxly is in the background. Message text, names, and room details stay private. Your notification categories and deafen setting still apply; Voxly plays the sound once.", tr: "Voxly arka plandayken bildirim gösterir. Mesaj metni, adlar ve oda bilgileri gizli kalır. Bildirim kategorileriniz ve sağırlaştırma ayarınız geçerlidir; bildirim sesini Voxly bir kez çalar." };
pub const DESKTOP_NOTIFICATIONS_ON: Word = Word { en: "Enabled for this account on this installation.", tr: "Bu kurulumdaki bu hesap için etkin." };
pub const DESKTOP_NOTIFICATIONS_OFF: Word = Word { en: "Off. Enable to request notification permission.", tr: "Kapalı. Bildirim izni istemek için etkinleştirin." };
pub const DESKTOP_NOTIFICATIONS_DENIED: Word = Word { en: "Notification permission is blocked. Use Reset notification permission below. If the button is missing, install the latest Voxly desktop build.", tr: "Bildirim izni engellenmiş. Aşağıdaki Bildirim iznini sıfırla düğmesini kullanın. Düğme yoksa en güncel Voxly masaüstü sürümünü yükleyin." };
pub const DESKTOP_NOTIFICATIONS_UNAVAILABLE: Word = Word { en: "This desktop runtime does not support silent notifications.", tr: "Bu masaüstü çalışma ortamı sessiz bildirimleri desteklemiyor." };
pub const DESKTOP_SETTINGS_MICROPHONE_RESET: Word = Word { en: "Reset microphone permission", tr: "Mikrofon iznini sıfırla" };
pub const DESKTOP_SETTINGS_CAMERA_RESET: Word = Word { en: "Reset camera permission", tr: "Kamera iznini sıfırla" };
pub const DESKTOP_SETTINGS_PERMISSION_RESET_HINT: Word = Word { en: "Accidentally blocked access? Clear the saved decision for this Installation only, then try the microphone test, voice or camera again. Windows privacy settings still apply.", tr: "Erişimi yanlışlıkla mı engellediniz? Yalnızca bu Installation için kayıtlı kararı temizleyin, sonra mikrofon testini, ses kanalını veya kamerayı yeniden deneyin. Windows gizlilik ayarları geçerli olmaya devam eder." };
pub const DESKTOP_SETTINGS_MICROPHONE_RESET_DONE: Word = Word { en: "Microphone permission reset. Start a microphone test or join voice to try again.", tr: "Mikrofon izni sıfırlandı. Yeniden denemek için mikrofon testini başlatın veya ses kanalına katılın." };
pub const DESKTOP_SETTINGS_CAMERA_RESET_DONE: Word = Word { en: "Camera permission reset. Turn on your camera to try again.", tr: "Kamera izni sıfırlandı. Yeniden denemek için kameranızı açın." };
pub const DESKTOP_SETTINGS_PERMISSION_RESET_FAILED: Word = Word { en: "Permission could not be reset. Update Voxly and try again.", tr: "İzin sıfırlanamadı. Voxly’yi güncelleyip tekrar deneyin." };
pub const DESKTOP_NOTIFICATIONS_RESET: Word = Word { en: "Reset notification permission", tr: "Bildirim iznini sıfırla" };
pub const DESKTOP_NOTIFICATIONS_RESET_FAILED: Word = Word { en: "Permission could not be reset. Finish your call, quit and reopen Voxly, then try again.", tr: "İzin sıfırlanamadı. Görüşmenizi bitirin, Voxly’den çıkıp yeniden açın ve tekrar deneyin." };
pub const DESKTOP_NOTIFICATIONS_RESET_DONE: Word = Word { en: "Permission reset. Enable notifications again. If still blocked, finish your call, quit and reopen Voxly, then try again.", tr: "İzin sıfırlandı. Bildirimleri tekrar etkinleştirin. Hâlâ engelleniyorsa görüşmenizi bitirin, Voxly’den çıkıp yeniden açın ve tekrar deneyin." };
pub const DESKTOP_NOTIFICATIONS_SAVE_FAILED: Word = Word { en: "The notification preference could not be saved. Try again.", tr: "Bildirim tercihi kaydedilemedi. Tekrar deneyin." };
pub const DESKTOP_NOTIFICATIONS_MESSAGE: Word = Word { en: "You have a new message.", tr: "Yeni bir mesajınız var." };
pub const DESKTOP_NOTIFICATIONS_PEER_JOINED: Word = Word { en: "Someone joined your voice room.", tr: "Ses odanıza biri katıldı." };
pub const DESKTOP_NOTIFICATIONS_PEER_LEFT: Word = Word { en: "Someone left your voice room.", tr: "Ses odanızdan biri ayrıldı." };
pub const DESKTOP_NOTIFICATIONS_SCREEN_STARTED: Word = Word { en: "Screen sharing started in your voice room.", tr: "Ses odanızda ekran paylaşımı başladı." };
pub const DESKTOP_NOTIFICATIONS_SCREEN_STOPPED: Word = Word { en: "Screen sharing stopped in your voice room.", tr: "Ses odanızda ekran paylaşımı sona erdi." };
pub const DESKTOP_NOTIFICATIONS_CONNECTION_LOST: Word = Word { en: "Your connection was interrupted.", tr: "Bağlantınız kesintiye uğradı." };
pub const DESKTOP_NOTIFICATIONS_CONNECTION_RESTORED: Word = Word { en: "Your connection was restored.", tr: "Bağlantınız yeniden kuruldu." };
pub const AUDIO_MICROPHONE_TEST_ERROR_TITLE: Word = Word { en: "Microphone monitoring failed", tr: "Mikrofon dinleme başlatılamadı" };
pub const AUDIO_CLOSE_SETTINGS: Word = Word { en: "Close audio settings", tr: "Ses ayarlarını kapat" };
pub const VOICE_NO_SCREEN_AUDIO: Word = Word { en: "This share has no audio", tr: "Bu paylaşımda ses yok" };
pub const ACCESS_CLAIM_INVALID: Word = Word { en: "Access link is invalid", tr: "Erişim linki geçersiz" };
pub const ACCESS_CLAIM_INVALID_COPY: Word = Word { en: "Ask the server owner for a new access link.", tr: "Sunucu owner’ından yeni bir erişim linki iste." };
pub const ACCESS_CLAIM_RESTORING: Word = Word { en: "Restoring your account…", tr: "Hesabın geri yükleniyor…" };
pub const ACCESS_CLAIM_RESTORING_COPY: Word = Word { en: "This secure link can be used once.", tr: "Bu güvenli link yalnızca bir kez kullanılabilir." };
pub const AUTH_SIGN_OUT_COPY: Word = Word { en: "You will need a new access link to return on this device.", tr: "Bu cihazda geri dönmek için yeni bir erişim linki gerekecek." };
pub const AUTH_SIGN_OUT_TITLE: Word = Word { en: "Sign out?", tr: "Oturum kapatılsın mı?" };
pub const CHANNEL_CREATE: Word = Word { en: "Create", tr: "Oluştur" };
pub const CHANNEL_CREATE_TEXT: Word = Word { en: "Create text channel", tr: "Yazı kanalı oluştur" };
pub const CHANNEL_CREATE_VOICE: Word = Word { en: "Create voice channel", tr: "Ses kanalı oluştur" };
pub const CHANNEL_CREATING: Word = Word { en: "Creating…", tr: "Oluşturuluyor…" };
pub const CHANNEL_CREATE_IN_CATEGORY: Word = Word { en: "Create a channel in {category}", tr: "{category} kategorisine kanal ekle" };
pub const CHANNEL_CREATE_FAILED: Word = Word { en: "Channel could not be created.", tr: "Kanal oluşturulamadı." };
pub const CHANNEL_DRAG_HANDLE: Word = Word { en: "Drag {channel} to move it, or use the arrow keys to reorder it", tr: "Taşımak için {channel} öğesini sürükle veya ok tuşlarıyla sırala" };
pub const CHANNEL_LAYOUT_FAILED: Word = Word { en: "Channel order could not be saved. The previous order was restored.", tr: "Kanal sırası kaydedilemedi. Önceki düzen geri yüklendi." };
pub const CHANNEL_MOVE_DOWN: Word = Word { en: "Move channel down", tr: "Kanalı aşağı taşı" };
pub const CHANNEL_MOVE_TO: Word = Word { en: "Move to category", tr: "Kategoriye taşı" };
pub const CHANNEL_MOVE_UP: Word = Word { en: "Move channel up", tr: "Kanalı yukarı taşı" };
pub const CHANNEL_NAME_TOO_SHORT: Word = Word { en: "Use at least 2 characters.", tr: "En az 2 karakter kullanın." };
pub const CHANNEL_TEXT_NAME: Word = Word { en: "Text channel name", tr: "Yazı kanalı adı" };
pub const CHANNEL_TYPE: Word = Word { en: "Channel type", tr: "Kanal türü" };
pub const CHANNEL_TYPE_TEXT: Word = Word { en: "Text", tr: "Yazı" };
pub const CHANNEL_TYPE_VOICE: Word = Word { en: "Voice", tr: "Ses" };
pub const CHANNEL_VOICE_NAME: Word = Word { en: "Voice channel name", tr: "Ses kanalı adı" };
pub const ORGANIZER_BACK: Word = Word { en: "Back", tr: "Geri" };
pub const ORGANIZER_CHOOSE_CATEGORY: Word = Word { en: "Create a category", tr: "Kategori oluştur" };
pub const ORGANIZER_CHOOSE_CHANNEL: Word = Word { en: "Create a channel", tr: "Kanal oluştur" };
pub const ORGANIZER_CREATE_CATEGORY_TITLE: Word = Word { en: "Create category", tr: "Kategori oluştur" };
pub const ORGANIZER_CREATE_CHANNEL_TITLE: Word = Word { en: "Create channel", tr: "Kanal oluştur" };
pub const ORGANIZER_CREATE_TITLE: Word = Word { en: "Create category or channel", tr: "Kategori veya kanal oluştur" };
pub const ORGANIZER_NEXT: Word = Word { en: "Next", tr: "İleri" };
pub const ORGANIZER_ACCESS_COPY: Word = Word { en: "Leave it open to everyone, or make it private and choose who gets in. You can change this later from the channel menu.", tr: "Herkese açık bırakın ya da özel yapıp kimlerin girebileceğini seçin. Bunu daha sonra kanal menüsünden değiştirebilirsiniz." };
pub const CATEGORY_ACTIONS_FOR: Word = Word { en: "Actions for {category}", tr: "{category} kategori işlemleri" };
pub const CATEGORY_COLLAPSE: Word = Word { en: "Collapse {category}", tr: "{category} kategorisini daralt" };
pub const CATEGORY_CREATE: Word = Word { en: "Create category", tr: "Kategori oluştur" };
pub const CATEGORY_CREATE_CHANNEL_IN: Word = Word { en: "Create channel in {category}", tr: "{category} içinde kanal oluştur" };
pub const CATEGORY_CREATE_FAILED: Word = Word { en: "Category could not be created.", tr: "Kategori oluşturulamadı." };
pub const CATEGORY_DELETE: Word = Word { en: "Delete category", tr: "Kategoriyi sil" };
pub const CATEGORY_DELETE_COPY: Word = Word { en: "Channels in this category will be kept and moved to Uncategorized.", tr: "Bu kategorideki kanallar silinmez; Kategorisiz alanına taşınır." };
pub const CATEGORY_DELETE_FAILED: Word = Word { en: "Category could not be deleted.", tr: "Kategori silinemedi." };
pub const CATEGORY_DELETE_TITLE: Word = Word { en: "Delete {category}?", tr: "{category} kategorisi silinsin mi?" };
pub const CATEGORY_DRAG_HANDLE: Word = Word { en: "Drag {category} to reorder it, or use the arrow keys", tr: "{category} kategorisini sürükle veya ok tuşlarıyla sırala" };
pub const CATEGORY_EXPAND: Word = Word { en: "Expand {category}", tr: "{category} kategorisini genişlet" };
pub const CATEGORY_NAME: Word = Word { en: "Category name", tr: "Kategori adı" };
pub const CATEGORY_RENAME: Word = Word { en: "Rename category", tr: "Kategoriyi yeniden adlandır" };
pub const CATEGORY_RENAME_FAILED: Word = Word { en: "Category could not be renamed.", tr: "Kategori yeniden adlandırılamadı." };
pub const CATEGORY_MOVE_DOWN: Word = Word { en: "Move category down", tr: "Kategoriyi aşağı taşı" };
pub const CATEGORY_MOVE_UP: Word = Word { en: "Move category up", tr: "Kategoriyi yukarı taşı" };
pub const COMMON_EXIT_FULLSCREEN: Word = Word { en: "Exit full screen", tr: "Tam ekrandan çık" };
pub const INVITE_NICKNAME_PLACEHOLDER: Word = Word { en: "Wren…", tr: "Kerem…" };
pub const ROOM_DELETE_MESSAGE_COPY: Word = Word { en: "This message will be permanently removed.", tr: "Bu mesaj kalıcı olarak kaldırılacak." };
pub const ROOM_TEXT_ROOM: Word = Word { en: "Text room", tr: "Yazı odası" };
pub const AUDIO_ERROR_LOAD: Word = Word { en: "Audio devices could not be loaded.", tr: "Ses cihazları yüklenemedi." };
pub const AUDIO_ERROR_OUTPUT_CHANGE: Word = Word { en: "Audio output could not be changed.", tr: "Ses çıkışı değiştirilemedi." };
pub const AUDIO_ERROR_OUTPUT_RESTORE: Word = Word { en: "Audio output could not be restored.", tr: "Ses çıkışı geri yüklenemedi." };
pub const AUDIO_ERROR_UNAVAILABLE: Word = Word { en: "Audio devices are unavailable in this browser.", tr: "Bu tarayıcıda ses cihazları kullanılamıyor." };
pub const VOICE_ERROR_CAMERA: Word = Word { en: "Camera could not be enabled.", tr: "Kamera açılamadı." };
pub const VOICE_ERROR_CAMERA_BLOCKED_DESKTOP: Word = Word { en: "The camera is blocked. In Windows Settings → Privacy & security → Camera, allow access for desktop apps. If it is already on, use Reset camera permission in Settings → Audio.", tr: "Kamera engellenmiş. Windows Ayarları → Gizlilik ve güvenlik → Kamera bölümünde masaüstü uygulamalarının erişimine izin verin. Zaten açıksa Ayarlar → Ses içindeki Kamera iznini sıfırla düğmesini kullanın." };
pub const VOICE_ERROR_CAMERA_MISSING: Word = Word { en: "No camera was found. Connect one and try again.", tr: "Kamera bulunamadı. Bir kamera bağlayıp yeniden deneyin." };
pub const VOICE_ERROR_CAMERA_PERMISSION_DENIED: Word = Word { en: "Camera permission was denied.", tr: "Kamera izni reddedildi." };
pub const VOICE_ERROR_CAMERA_UNAVAILABLE: Word = Word { en: "The camera could not be started. Another app may be using it.", tr: "Kamera başlatılamadı. Başka bir uygulama kullanıyor olabilir." };
pub const VOICE_ERROR_DEAFEN_STATE: Word = Word { en: "Could not update deafen state.", tr: "Sağırlaştırma durumu güncellenemedi." };
pub const VOICE_ERROR_JOIN: Word = Word { en: "Could not join voice.", tr: "Ses odasına katılınamadı." };
pub const VOICE_ERROR_MICROPHONE_DISCONNECTED: Word = Word { en: "Microphone disconnected. Reconnect it, then select Unmute mic in the voice dock.", tr: "Mikrofon bağlantısı kesildi. Yeniden bağlayıp ses panelindeki Mikrofonu aç düğmesine bas." };
pub const VOICE_ERROR_MICROPHONE_BLOCKED_DESKTOP: Word = Word { en: "The microphone is blocked. In Windows Settings → Privacy & security → Microphone, allow access for desktop apps. If it is already on, use Reset microphone permission in Settings → Audio.", tr: "Mikrofon engellenmiş. Windows Ayarları → Gizlilik ve güvenlik → Mikrofon bölümünde masaüstü uygulamalarının erişimine izin verin. Zaten açıksa Ayarlar → Ses içindeki Mikrofon iznini sıfırla düğmesini kullanın." };
pub const VOICE_ERROR_MICROPHONE_MISSING: Word = Word { en: "The microphone was not found. Connect it, or choose another one in Settings → Audio.", tr: "Mikrofon bulunamadı. Mikrofonu bağlayın veya Ayarlar → Ses bölümünden başka bir tane seçin." };
pub const VOICE_ERROR_MICROPHONE_PERMISSION_DENIED: Word = Word { en: "Microphone permission was denied.", tr: "Mikrofon izni reddedildi." };
pub const VOICE_ERROR_MICROPHONE_PERMISSION_REQUIRED: Word = Word { en: "Microphone permission is required to join voice.", tr: "Ses odasına katılmak için mikrofon izni gerekiyor." };
pub const VOICE_ERROR_MICROPHONE_UNAVAILABLE: Word = Word { en: "The microphone could not be started. Another app may be using it.", tr: "Mikrofon başlatılamadı. Başka bir uygulama kullanıyor olabilir." };
pub const VOICE_ERROR_MICROPHONE_REOPEN: Word = Word { en: "The microphone could not be reopened. Using the previous microphone.", tr: "Mikrofon yeniden açılamadı. Önceki mikrofon kullanılıyor." };
pub const VOICE_ERROR_RECOVER_PEER: Word = Word { en: "Could not recover peer connection.", tr: "Bağlantı kurtarılamadı." };
pub const VOICE_ERROR_REFRESH_PEER: Word = Word { en: "Could not refresh peer connection.", tr: "Bağlantı yenilenemedi." };
pub const VOICE_ERROR_RESTORE_STREAM: Word = Word { en: "Could not restore stream connection.", tr: "Yayın bağlantısı geri yüklenemedi." };
pub const VOICE_ERROR_RESTORE_VOICE: Word = Word { en: "Could not restore voice connection.", tr: "Ses bağlantısı geri yüklenemedi." };
pub const VOICE_ERROR_RTC_CONFIG: Word = Word { en: "Could not apply refreshed RTC configuration.", tr: "Yenilenen RTC ayarları uygulanamadı." };
pub const VOICE_ERROR_RTC_CONFIG_UNAVAILABLE: Word = Word { en: "RTC connection configuration could not be loaded. Retrying.", tr: "RTC bağlantı ayarları yüklenemedi. Yeniden deneniyor." };
pub const VOICE_ERROR_SCREEN_SHARE: Word = Word { en: "Screen share could not be enabled.", tr: "Ekran paylaşımı açılamadı." };
pub const VOICE_ERROR_SCREEN_SHARE_PERMISSION_DENIED: Word = Word { en: "Screen share permission was denied.", tr: "Ekran paylaşımı izni reddedildi." };
pub const VOICE_ERROR_SIGNAL: Word = Word { en: "RTC signal could not be handled.", tr: "RTC sinyali işlenemedi." };
pub const VOICE_ERROR_SOCKET_DISCONNECTED: Word = Word { en: "Socket is not connected.", tr: "Sunucu bağlantısı yok." };
pub const VOICE_ERROR_START_PEER: Word = Word { en: "Could not start peer connection.", tr: "Bağlantı başlatılamadı." };
pub const VOICE_ERROR_UPDATE_MEDIA: Word = Word { en: "Could not update media.", tr: "Medya güncellenemedi." };
pub const VOICE_ERROR_VISUAL_LIMIT: Word = Word { en: "Visual limit reached.", tr: "Görüntü sınırına ulaşıldı." };
pub const SYSTEM_LOADING_APP: Word = Word { en: "Loading application", tr: "Uygulama yükleniyor" };
pub const SYSTEM_CHECK_BACKEND: Word = Word { en: "Check the backend process and reload.", tr: "Backend sürecini kontrol edip yeniden yükle." };
pub const SYSTEM_CHECKING_SESSION: Word = Word { en: "Checking the local session.", tr: "Yerel oturum kontrol ediliyor." };
pub const SYSTEM_COULD_NOT_START: Word = Word { en: "Voxly could not start", tr: "Voxly başlatılamadı" };
pub const SYSTEM_LOADING_VOXLY: Word = Word { en: "Loading Voxly", tr: "Voxly yükleniyor" };

/// Each language by its own name.
pub const LANGUAGE_NAMES: Word = Word { en: "English", tr: "Türkçe" };

#[cfg(test)]
pub const ALL: &[Word] = &[
    CHAT_EMOJI_PICKER,
    CHAT_EMOJI_SEARCH,
    CHAT_EMOJI_CATEGORIES,
    CHAT_EMOJI_PREVIEW,
    CHAT_EMOJI_PREVIEW_HINT,
    CHAT_EMOJI_RECENT,
    CHAT_EMOJI_TRAVEL,
    CHAT_EMOJI_FACES,
    CHAT_EMOJI_GESTURES,
    CHAT_EMOJI_SYMBOLS,
    CHAT_EMOJI_ACTIVITIES,
    CHAT_EMOJI_NATURE,
    CHAT_EMOJI_FOOD,
    CHAT_EMOJI_OBJECTS,
    CHAT_ADD_EMOJI,
    CHAT_NO_RESULTS,
    CHAT_MENTION_PEOPLE,
    CHAT_OWNER,
    CHAT_MEMBER,
    CHAT_ONLINE,
    CHAT_OFFLINE,
    CHAT_EVERYONE_HELP,
    CHAT_HERE_HELP,
    PROFILE_CARD_OPEN,
    PROFILE_CARD_ACCOUNT_NICKNAME,
    PROFILE_CARD_MENTION,
    PROFILE_CARD_COPY_CODE,
    PROFILE_CARD_MEMBER_SINCE,
    PROFILE_CARD_MUTUAL_SERVERS,
    PROFILE_CARD_LOAD_FAILED,
    CHAT_PIN_NOTICE,
    CHAT_PIN_NOTICE_MESSAGE,
    CHAT_PIN_NOTICE_PINS,
    CHAT_PIN_QUOTE,
    CHAT_PIN_CONFIRM_TITLE,
    CHAT_PIN_CONFIRM_COPY,
    CHAT_PIN_CONFIRM,
    CHAT_UNPIN_CONFIRM_TITLE,
    CHAT_UNPIN_CONFIRM_COPY,
    CHAT_UNPIN_CONFIRM,
    CHAT_PIN_SHIFT_TIP,
    CHAT_UNPIN_FOR,
    CHAT_PINS_TIP,
    CHAT_JUMP,
    CHAT_JUMP_FOR,
    CHAT_FORMER_MEMBER,
    CHAT_REACTION_LIMIT,
    CHAT_ACTION_FAILED,
    CHAT_REACTIONS,
    CHAT_REMOVE_OWN_REACTION,
    CHAT_ADD_REACTION,
    CHAT_REACTION_DETAILS,
    CHAT_ADD_REACTION_PICKER,
    CHAT_QUICK_REACT,
    CHAT_QUICK_UNREACT,
    CHAT_MESSAGE_TOOLBAR,
    CHAT_NO_REACTIONS,
    CHAT_CLEAR_EMOJI_REACTIONS,
    CHAT_CLEAR_ALL_REACTIONS,
    CHAT_PIN,
    CHAT_UNPIN,
    CHAT_PINS,
    CHAT_NO_PINS,
    CHAT_BACK_TO_LATEST,
    CHAT_CONTEXT_ERROR,
    CHAT_PINNED,
    CHAT_WELCOME_NOTICE,
    CHAT_WELCOME_QUOTE,
    CHAT_WELCOME_WAVE,
    CHAT_WELCOME_WAVE_LABEL,
    CHAT_WELCOME_WAVE_FAILED,
    CHAT_MENTIONED,
    SERVER_MENTIONS,
    SERVER_MENTION,
    SERVER_UNREAD_MESSAGES,
    CHANNEL_MENTIONS,
    CHANNEL_MENTION,
    CHANNEL_UNREAD,
    CHANNEL_SETTINGS,
    CHANNEL_SETTINGS_FOR,
    NOTIFY_MUTE_CHANNEL,
    NOTIFY_UNMUTE_CHANNEL,
    NOTIFY_MUTE_CHANNEL_FOR,
    NOTIFY_UNMUTE_CHANNEL_FOR,
    NOTIFY_MARK_READ,
    NOTIFY_CHANNEL_OPTIONS,
    NOTIFY_CHANNEL_OPTIONS_FOR,
    NOTIFY_SETTINGS,
    NOTIFY_CURRENT,
    NOTIFY_LEVEL_SERVER,
    NOTIFY_LEVEL_ALL,
    NOTIFY_LEVEL_MENTIONS,
    NOTIFY_LEVEL_NOTHING,
    CHAT_NEW_MESSAGES_SINCE,
    CHAT_NEW_MESSAGE_SINCE,
    CHAT_NEW_MESSAGES_COUNT,
    CHAT_NEW_MESSAGES_JUMP,
    CHAT_NEW_DIVIDER,
    CHAT_NEW_DIVIDER_LABEL,
    CHAT_MEMBERS_MATCHING,
    CHAT_MEMBERS_HEADING,
    CHAT_MENTION_SUGGESTIONS,
    CHAT_ROLES_HEADING,
    CHAT_COLLECTIVE_HEADING,
    CHAT_ROLE_HELP,
    CHAT_DELETED_ROLE,
    ROLES_MENTIONABLE,
    ROLES_MENTIONABLE_HELP,
    AUDIT_CHANGE_MENTIONABLE,
    SERVER_VOICE_SELF,
    SERVER_VOICE_OCCUPIED,
    SERVER_NOTIFICATION_MENU,
    SERVER_MUTE_NOTIFICATIONS,
    SERVER_UNMUTE_NOTIFICATIONS,
    SERVER_MUTE15M,
    SERVER_MUTE1H,
    SERVER_MUTE3H,
    SERVER_MUTE8H,
    SERVER_MUTE24H,
    SERVER_MUTE_INDEFINITE,
    SERVER_NOTIFICATION_SAVE_FAILED,
    SERVER_NOTIFICATION_LOAD_FAILED,
    VOICE_SCREEN_CONNECTION_WARNING,
    SERVER_CURRENT,
    SERVER_CURRENT_COPY,
    SERVER_CREATE_NEW,
    SERVER_CREATE_COPY,
    CHANNEL_NAME,
    CHANNEL_RENAME,
    VOICE_NOTICE_CHANNEL_ACCESS_REVOKED,
    CHANNEL_PRIVATE,
    CHANNEL_NO_ACCESS_VOICE,
    CHANNEL_READ_ONLY,
    CHANNEL_ACCESS,
    CHANNEL_ACCESS_TITLE,
    CHANNEL_ACCESS_PRIVATE,
    CHANNEL_ACCESS_PRIVATE_HINT,
    CHANNEL_ACCESS_ROLES,
    CHANNEL_ACCESS_ADMINISTRATOR_ALWAYS,
    CHANNEL_ACCESS_VISIBILITY,
    CHANNEL_ACCESS_HIDDEN,
    CHANNEL_ACCESS_LISTED,
    CHANNEL_ACCESS_LISTED_HINT,
    CHANNEL_ACCESS_HIDDEN_HINT,
    CHANNEL_ACCESS_SELECTED,
    CHANNEL_ACCESS_MEMBERS,
    CHANNEL_ACCESS_SEARCH,
    CHANNEL_ACCESS_OWNER_ALWAYS,
    CHANNEL_ACCESS_NO_MEMBERS,
    CHANNEL_ACCESS_AFK_LOCKED,
    CHANNEL_ACCESS_WELCOME_LOCKED,
    CHANNEL_ACCESS_SAVE,
    CHANNEL_ACCESS_FAILED,
    CHANNEL_NAME_LENGTH,
    CHANNEL_RENAME_FAILED,
    VOICE_HIDE_PEOPLE,
    VOICE_SHOW_PEOPLE,
    VOICE_MICROPHONE_AND_HEADSET,
    VOICE_CALL_CONTROLS,
    VOICE_STREAM_QUALITY,
    AUDIO_CAPTURE_FAULT,
    AUDIO_OPEN_SETTINGS,
    COMMON_RETRY,
    SETTINGS_DESKTOP,
    SETTINGS_SHORTCUTS,
    DESKTOP_SETTINGS_QUIT_ON_CLOSE,
    DESKTOP_SETTINGS_QUIT_ON_CLOSE_HINT,
    DESKTOP_SETTINGS_UPDATE_REQUIRED,
    DESKTOP_SETTINGS_RESET,
    DESKTOP_SETTINGS_EDIT_KEYBIND,
    DESKTOP_SETTINGS_STOP_RECORDING,
    DESKTOP_SETTINGS_RECORDING_HINT,
    DESKTOP_SETTINGS_RECORDING_EXPIRED,
    DESKTOP_SETTINGS_RECORDING_EXPIRED_RETRY,
    DESKTOP_SETTINGS_LOCAL,
    DESKTOP_SETTINGS_DEFAULT,
    DESKTOP_SETTINGS_NONE,
    DESKTOP_SETTINGS_STARTUP,
    DESKTOP_SETTINGS_HOME,
    DESKTOP_SETTINGS_FAILED,
    DESKTOP_SETTINGS_PENDING,
    DESKTOP_SETTINGS_DUPLICATE_OF,
    DESKTOP_SETTINGS_DUPLICATE,
    DESKTOP_SETTINGS_REQUIRED,
    DESKTOP_SETTINGS_CONFLICT,
    DESKTOP_SETTINGS_UNOBSERVED,
    DESKTOP_SETTINGS_MICROPHONE,
    DESKTOP_SETTINGS_MODE_HINT,
    DESKTOP_SETTINGS_MODE,
    DESKTOP_SETTINGS_OPEN_MIC,
    DESKTOP_SETTINGS_PUSH_TO_TALK,
    DESKTOP_SETTINGS_PUSH_TO_MUTE,
    DESKTOP_SETTINGS_DELAY_ENABLED,
    DESKTOP_SETTINGS_DELAY,
    DESKTOP_SETTINGS_EDIT_SHORTCUTS,
    DESKTOP_SETTINGS_EDIT_AUDIO,
    DESKTOP_SETTINGS_MUTE,
    DESKTOP_SETTINGS_DEAFEN,
    DESKTOP_SETTINGS_PRESS,
    DESKTOP_SETTINGS_RECORD,
    DESKTOP_SETTINGS_SAVE,
    DESKTOP_SETTINGS_CLEAR,
    DESKTOP_SETTINGS_INVALID,
    DESKTOP_SETTINGS_DRAFT,
    DESKTOP_SETTINGS_ACTIVE,
    DESKTOP_SETTINGS_SHORTCUT_HINT,
    DESKTOP_OPEN,
    DESKTOP_DOWNLOAD,
    DESKTOP_OPEN_IN_APP,
    DESKTOP_APP,
    DESKTOP_APP_HINT,
    DESKTOP_PREPARE_FAILED,
    DESKTOP_UPDATE_AVAILABLE,
    DESKTOP_UPDATE_DOWNLOADING,
    DESKTOP_UPDATE_READY,
    DESKTOP_UPDATE_INSTALLING,
    DESKTOP_UPDATE_ERROR,
    DESKTOP_UPDATE_INVALID,
    DESKTOP_UPDATE_REVIEW_ERROR,
    DESKTOP_UPDATE_MANAGE,
    SETTINGS_GENERAL,
    SETTINGS_NOTIFICATIONS,
    SETTINGS_ABOUT,
    SETTINGS_DESKTOP_VERSION,
    SETTINGS_WEB_VERSION,
    SETTINGS_INTERFACE,
    DESKTOP_OPEN_HINT,
    CLIENT_UPDATE_READY,
    CLIENT_UPDATE_AFTER_CALL,
    CLIENT_UPDATE_RELOAD,
    COMMON_ACTIONS,
    COMMON_ACTIVE,
    COMMON_APPEARANCE,
    COMMON_AUTO,
    COMMON_BACK_TO_CHAT,
    COMMON_BAN,
    COMMON_BANNED,
    COMMON_BOT,
    COMMON_CAMERA,
    COMMON_CAMERA_OFF,
    COMMON_CHECKING,
    COMMON_CONNECTED,
    COMMON_COPY,
    COMMON_CREATE_INVITE,
    COMMON_DARK,
    COMMON_CANCEL,
    COMMON_CLOSE,
    COMMON_COPY_FAILED,
    COMMON_DONE,
    SETTINGS_TITLE,
    SETTINGS_ACCOUNT,
    SETTINGS_AUDIO,
    SETTINGS_APPEARANCE,
    SETTINGS_PRIVACY,
    SETTINGS_PROFILE,
    SETTINGS_TIME_FORMAT,
    SETTINGS_TIME_FORMAT12,
    SETTINGS_TIME_FORMAT24,
    PRIVACY_EXTERNAL_PREVIEWS,
    PRIVACY_EXTERNAL_PREVIEWS_HINT,
    PRIVACY_ENABLE_ALL,
    PRIVACY_DISABLE_ALL,
    ACCOUNT_DELETION_TITLE,
    ACCOUNT_DELETION_REQUEST_TITLE,
    ACCOUNT_DELETION_REQUEST_COPY,
    ACCOUNT_DELETION_CONFIRM_NICKNAME,
    ACCOUNT_DELETION_PERMANENT_CONFIRM,
    ACCOUNT_DELETION_SEND_REQUEST,
    ACCOUNT_DELETION_REQUESTED,
    ACCOUNT_DELETION_PENDING_TITLE,
    ACCOUNT_DELETION_PENDING_COPY,
    ACCOUNT_DELETION_CANCEL_REQUEST,
    ACCOUNT_DELETION_CANCELLED,
    ACCOUNT_DELETION_CANCELLED_STATE,
    ACCOUNT_DELETION_REJECTED,
    ACCOUNT_DELETION_COOLDOWN,
    ACCOUNT_DELETION_COOLDOWN_REMAINING,
    ACCOUNT_DELETION_LOAD_FAILED,
    ACCOUNT_DELETION_REQUEST_FAILED,
    ACCOUNT_DELETION_CANCEL_FAILED,
    OWNER_ACCOUNTS_DELETION_REQUESTS,
    OWNER_ACCOUNTS_DELETION_REQUESTS_COPY,
    OWNER_ACCOUNTS_REQUESTED_ON,
    OWNER_ACCOUNTS_PENDING_REQUESTS,
    OWNER_ACCOUNTS_NO_DELETION_REQUESTS,
    OWNER_ACCOUNTS_APPROVE_DELETION,
    OWNER_ACCOUNTS_REJECT_DELETION,
    OWNER_ACCOUNTS_APPROVE_TITLE,
    OWNER_ACCOUNTS_APPROVE_COPY,
    OWNER_ACCOUNTS_REJECT_TITLE,
    OWNER_ACCOUNTS_REJECT_COPY,
    OWNER_ACCOUNTS_BACK,
    OWNER_ACCOUNTS_ALL,
    OWNER_ACCOUNTS_PEOPLE,
    OWNER_ACCOUNTS_BOTS,
    OWNER_ACCOUNTS_MEMBERSHIPS,
    OWNER_ACCOUNTS_VIEW,
    OWNER_ACCOUNTS_ACCOUNTS,
    OWNER_ACCOUNTS_ACCOUNTS_COPY,
    OWNER_ACCOUNTS_SEARCH,
    OWNER_ACCOUNTS_SEARCH_ACTION,
    OWNER_ACCOUNTS_NO_ACCOUNTS_FOUND,
    OWNER_ACCOUNTS_SELECT_PROMPT,
    OWNER_ACCOUNTS_ONE_SERVER,
    OWNER_ACCOUNTS_SERVER_COUNT,
    OWNER_ACCOUNTS_DELETED_STATE,
    OWNER_ACCOUNTS_DELETE_NOW,
    OWNER_ACCOUNTS_DELETE_TITLE,
    OWNER_ACCOUNTS_DELETE_COPY,
    OWNER_ACCOUNTS_PROTECTED,
    OWNER_ACCOUNTS_DELETED,
    OWNER_ACCOUNTS_LOAD_FAILED,
    OWNER_ACCOUNTS_ACTION_FAILED,
    ACCOUNT_LIFECYCLE_MEMBERSHIP_ACTIVE,
    ACCOUNT_LIFECYCLE_MEMBERSHIP_BANNED,
    ACCOUNT_LIFECYCLE_MEMBERSHIP_REMOVED,
    SETTINGS_OPEN,
    NOTIFICATION_VOICE_ERROR_TITLE,
    NOTIFICATION_VOICE_NOTICE_TITLE,
    NOTIFICATION_ACCOUNT_DELETION_REQUEST_TITLE,
    NOTIFICATION_ACCOUNT_DELETION_REQUEST_COPY,
    NOTIFICATION_SETTINGS_ERROR_TITLE,
    NOTIFICATION_DISMISS,
    NOTIFICATION_OCCURRENCES,
    NOTIFICATION_REGION,
    COMMON_DELETE,
    COMMON_DELETED_MEMBER,
    COMMON_DELETE_FAILED,
    COMMON_DEAFEN,
    COMMON_DEAFENED,
    COMMON_END,
    COMMON_EDIT,
    COMMON_EXPIRY,
    COMMON_FULLSCREEN,
    COMMON_INVITE,
    COMMON_LANGUAGE,
    COMMON_LEAVE,
    COMMON_LIGHT,
    COMMON_LOADING,
    COMMON_LIVE,
    COMMON_LOGOUT,
    COMMON_MEMBER,
    COMMON_MEMBERS,
    COMMON_MESSAGE,
    COMMON_MIC,
    COMMON_MUTE_MIC,
    COMMON_MUTED,
    COMMON_NO_EXPIRY,
    COMMON_OFFLINE,
    COMMON_ONLINE,
    COMMON_OWNER,
    COMMON_PRIVATE_ROOM,
    COMMON_REVOKE,
    COMMON_ROLE,
    COMMON_ROOMS,
    COMMON_SEND,
    COMMON_SENDING,
    COMMON_SAVE,
    COMMON_SESSION,
    COMMON_SESSIONS,
    COMMON_SHARE,
    COMMON_SHARE_OFF,
    COMMON_START_CAMERA,
    COMMON_START_SCREEN_SHARE,
    COMMON_STOP_CAMERA,
    COMMON_STOP_SCREEN_SHARE,
    COMMON_UNDEAFEN,
    COMMON_UNMUTE_MIC,
    COMMON_STATE,
    COMMON_STATUS,
    COMMON_TYPE_TO_CONFIRM,
    COMMON_UNBAN,
    COMMON_USER,
    COMMON_USERS,
    BROWSER_STEAM_OVERLAY_LABEL,
    BROWSER_STEAM_OVERLAY_TITLE,
    BROWSER_STEAM_OVERLAY_STATUS,
    BROWSER_STEAM_OVERLAY_COPY,
    CONNECTION_CONNECTING,
    CONNECTION_CONNECTING_COPY,
    CONNECTION_LIVE,
    CONNECTION_LIVE_COPY,
    CONNECTION_OFFLINE,
    CONNECTION_OFFLINE_COPY,
    CONNECTION_RECONNECTING,
    CONNECTION_RECONNECTING_COPY,
    CONNECTION_BROWSER_OFFLINE,
    CONNECTION_SERVER_UNREACHABLE,
    CONNECTION_RETRY_ATTEMPT,
    DEVICES_LINK_DEVICE,
    LINK_TITLE,
    LINK_GUIDE_COPY,
    LINK_STEP1,
    LINK_STEP2,
    LINK_STEP3,
    LINK_GUIDE_CONTINUE,
    LINK_DONT_SHOW_AGAIN,
    LINK_HOW_IT_WORKS,
    LINK_SCAN_HINT,
    LINK_NEW_CODE,
    LINK_CODE_COPY,
    LINK_EXPIRES_PREFIX,
    LINK_EXPIRES_SUFFIX,
    LINK_EXPIRED,
    LINK_MINT_FAILED,
    LINK_ANSWER_FAILED,
    LINK_APPROVE_COPY,
    LINK_CONFIRMATION_LABEL,
    LINK_CONFIRMATION_HINT,
    LINK_APPROVE,
    LINK_REFUSE,
    LINK_REFUSED,
    LINK_LINKED,
    LINK_ENTER_TITLE,
    LINK_ENTER_COPY,
    LINK_CODE_LABEL,
    LINK_CODE_INVALID,
    LINK_CONTINUE,
    LINK_WAITING_TITLE,
    LINK_WAITING_COPY,
    LINK_START_OVER,
    DESKTOP_SIGN_IN_LAUNCH_WAITING,
    DESKTOP_SIGN_IN_RETURN_BROWSER,
    DESKTOP_SIGN_IN_USE_CODE,
    DESKTOP_SIGN_IN_EXPIRED_BROWSER,
    DESKTOP_SIGN_IN_TITLE,
    DESKTOP_SIGN_IN_COPY,
    DESKTOP_SIGN_IN_START_TITLE,
    DESKTOP_SIGN_IN_START_COPY,
    DESKTOP_SIGN_IN_START_SIGNED_OUT,
    DESKTOP_SIGN_IN_START,
    DESKTOP_SIGN_IN_WAITING,
    DESKTOP_SIGN_IN_REFUSED,
    DESKTOP_SIGN_IN_EXPIRED,
    DESKTOP_SIGN_IN_FAILED,
    DESKTOP_SIGN_IN_APPROVAL_TITLE,
    DESKTOP_SIGN_IN_APPROVAL_COPY,
    DESKTOP_SIGN_IN_SIGN_IN_FIRST,
    DESKTOP_SIGN_IN_APPROVED,
    RECOVERY_TITLE,
    RECOVERY_ENTER_COPY,
    RECOVERY_COST,
    RECOVERY_CODE_LABEL,
    RECOVERY_CONTINUE,
    RECOVERY_INVALID,
    RECOVERY_REVEAL_TITLE,
    RECOVERY_WHERE_TO_USE,
    RECOVERY_GUIDE_TITLE,
    RECOVERY_GUIDE_COPY,
    RECOVERY_GUIDE_STEP1,
    RECOVERY_GUIDE_STEP2,
    RECOVERY_GUIDE_STEP3,
    RECOVERY_GUIDE_CONTINUE,
    RECOVERY_NO_CODE,
    RECOVERY_HOW_IT_WORKS,
    RECOVERY_REVEAL_COPY,
    RECOVERY_COPY,
    RECOVERY_COPIED,
    RECOVERY_SAVED_CONFIRM,
    RECOVERY_SETTINGS_TITLE,
    RECOVERY_SETTINGS_HINT,
    RECOVERY_MISSING,
    RECOVERY_PRESENT,
    RECOVERY_CREATE,
    RECOVERY_REGENERATE,
    RECOVERY_REGENERATE_HINT,
    RECOVERY_REGENERATE_WARNING,
    RECOVERY_REGENERATE_CONFIRM,
    RECOVERY_OTHERS_SIGNED_OUT,
    RECOVERY_CREATE_FAILED,
    RECOVERY_LOST_DEVICE,
    VOICE_NOTICE_JOINED_ANOTHER_DEVICE,
    VOICE_NOTICE_JOINED_ANOTHER_ROOM,
    VOICE_NOTICE_OWNER_DISCONNECT,
    VOICE_NOTICE_ACCESS_REVOKED,
    VOICE_NOTICE_ROOM_GONE,
    LANDING_LINK_DEVICE,
    LANDING_RECOVER,
    SESSION_REVOKED,
    SESSION_ACCOUNT_DELETION_APPROVED,
    SESSION_ACCOUNT_DELETED_BY_OWNER,
    SESSION_REUSED,
    DEVICES_ARRIVED_BY_LINK,
    DEVICES_ARRIVED_BY_RECOVERY,
    DEVICES_TITLE,
    DEVICES_HINT,
    DEVICES_LOADING,
    DEVICES_LOAD_FAILED,
    DEVICES_SIGN_OUT,
    DEVICES_SIGN_OUT_TITLE,
    DEVICES_SIGN_OUT_COPY,
    DEVICES_SIGN_OUT_FAILED,
    DEVICES_THIS_DEVICE,
    DEVICES_LAST_USED,
    DEVICES_TODAY,
    DEVICES_YESTERDAY,
    DEVICES_DAYS_AGO,
    DEVICES_WHEN_UNKNOWN,
    VOICE_QUALITY_CONNECTED,
    VOICE_QUALITY_DETAILS,
    VOICE_QUALITY_LATENCY,
    VOICE_QUALITY_LATENCY_VALUE,
    VOICE_QUALITY_LOSS,
    VOICE_QUALITY_LOSS_VALUE,
    VOICE_QUALITY_ROUTE,
    VOICE_QUALITY_ROUTE_DIRECT,
    VOICE_QUALITY_ROUTE_RELAY,
    VOICE_QUALITY_ALONE,
    VOICE_QUALITY_MEASURING_DETAIL,
    MEMBER_LIST,
    MEMBER_SHOW_LIST,
    MEMBER_HIDE_LIST,
    VOICE_QUALITY_DOWNLOAD_DIAGNOSTICS,
    VOICE_QUALITY_RECOVERING,
    VOICE_QUALITY_RECOVERING_DETAIL,
    VOICE_QUALITY_SYMPTOM_GAPS,
    VOICE_QUALITY_UNSTABLE,
    VOICE_QUALITY_BREAKING,
    VOICE_QUALITY_MEASURING,
    VOICE_QUALITY_SYMPTOM_NONE,
    VOICE_QUALITY_SYMPTOM_LOSS,
    VOICE_QUALITY_SYMPTOM_JITTER,
    VOICE_QUALITY_SYMPTOM_SPEED_UP,
    VOICE_QUALITY_SYMPTOM_SLOW_DOWN,
    INVITE_ACCEPTED,
    INVITE_ASK_OWNER,
    INVITE_CHECKING,
    INVITE_CHOOSE_NAME,
    INVITE_CHOOSE_NICKNAME_ERROR,
    INVITE_CODE_LABEL,
    INVITE_SAVE_LINK,
    INVITE_COPY_LINK,
    INVITE_CREATE_ANOTHER,
    INVITE_CREATE_FAILED,
    INVITE_EXPIRY_REQUIRED,
    INVITE_LIMIT_REACHED,
    INVITE_CREATE_FOR,
    INVITE_QUICK_COPY,
    INVITE_HUMAN_CHECK,
    INVITE_JOIN,
    INVITE_JOIN_SERVER_TITLE,
    INVITE_JOIN_TITLE,
    INVITE_JOIN_EXISTING_COPY,
    INVITE_BACK_TO_HOME,
    INVITE_LINK_REQUIRED,
    INVITE_MISSING_COPY,
    INVITE_MISSING_TITLE,
    INVITE_NICKNAME,
    INVITE_ONE_USE_LEFT,
    INVITE_EXPIRY30M,
    INVITE_EXPIRY1H,
    INVITE_EXPIRY6H,
    INVITE_EXPIRY12H,
    INVITE_EXPIRY1D,
    INVITE_EXPIRY7D,
    INVITE_EXPIRY30D,
    INVITE_EXPIRY_NEVER,
    INVITE_ONE_USE,
    INVITE_USE_COUNT,
    INVITE_UNLIMITED_USES,
    INVITE_REMAINING_USES,
    INVITE_INVITER,
    INVITE_COUNTDOWN_DAYS,
    INVITE_USED_UNLIMITED,
    INVITE_USED_OF_LIMIT,
    INVITE_PASTE_ERROR,
    INVITE_ALREADY_MEMBER,
    INVITE_SERVER_BANNED,
    INVITE_PRIVATE_INVITE,
    INVITE_READY,
    INVITE_TURNSTILE_READY,
    INVITE_TURNSTILE_FAILED,
    INVITE_TURNSTILE_REQUIRED,
    INVITE_TURNSTILE_UNAVAILABLE,
    INVITE_UNAVAILABLE,
    INVITE_UNAVAILABLE_ERROR,
    INVITE_JOIN_SERVER,
    INVITE_MEMBER_COUNT,
    INVITE_ONE_MEMBER,
    INVITE_ONLINE_COUNT,
    INVITE_FORK_TITLE,
    INVITE_FORK_NEW,
    INVITE_FORK_NEW_COPY,
    INVITE_FORK_EXISTING,
    INVITE_FORK_EXISTING_COPY,
    INVITE_LINK_THEN_JOIN,
    INVITE_BACK,
    INVITE_SHOW_INVITE,
    INVITE_OPENING_APP,
    INVITE_OPENED_IN_APP,
    INVITE_OPENED_IN_APP_COPY,
    INVITE_CONTINUE_IN_BROWSER,
    INVITE_OPEN_IN_APP,
    INVITE_OR_USE_CODE,
    INVITE_APP_DID_NOT_OPEN,
    SERVER_JOIN_OPEN,
    SERVER_JOIN_TITLE,
    SERVER_JOIN_COPY,
    SERVER_JOIN_CONTINUE,
    SERVER_JOIN_INVALID,
    SERVER_JOIN_ELSEWHERE,
    SERVER_JOIN_ELSEWHERE_OPEN,
    SERVER_JOIN_ELSEWHERE_DESKTOP,
    SERVER_JOIN_COPY_ADDRESS,
    SERVER_JOIN_COPIED,
    LANDING_BRAND_SUBTITLE,
    LANDING_COPY,
    LANDING_FEATURES,
    LANDING_HAVE_INVITE,
    LANDING_INVITE_CTA,
    LANDING_LABEL,
    LANDING_LOW_FOOTPRINT_COPY,
    LANDING_LOW_FOOTPRINT_TITLE,
    LANDING_NAV,
    LANDING_OWNER_NOTE,
    SHELL_WORKSPACE_NAVIGATION,
    MEMBER_SEARCH,
    MEMBER_NO_RESULTS,
    LANDING_PRIVATE_ACCESS_COPY,
    LANDING_PRIVATE_ACCESS_TITLE,
    LANDING_SELF_HOSTED_COPY,
    LANDING_SELF_HOSTED_TITLE,
    LANDING_SELF_HOST_CTA,
    LANDING_TITLE,
    LANDING_VOICE_READY_COPY,
    LANDING_VOICE_READY_TITLE,
    OWNER_ACCESS,
    OWNER_ACCESS_LINK,
    OWNER_ACCESS_LINK_COPY,
    OWNER_ACCESS_LINK_FAILED,
    OWNER_ACCESS_LINK_FOR,
    OWNER_ACTION_FAILED,
    OWNER_BAN_CONFIRM,
    OWNER_INVITE_TABLE_COPY,
    OWNER_MEMBER_TABLE_COPY,
    OWNER_NO_INVITES,
    OWNER_NOTE_DELEGATION,
    OWNER_REVOKE_INVITE_TITLE,
    OWNER_SECTION_OVERVIEW,
    OWNER_STAT_ACTIVE_INVITES,
    OWNER_CREATE_COPY,
    OWNER_CREATE_INVITE_FOR,
    OWNER_TARGET_SERVER,
    OWNER_COPIED,
    OWNER_COPY_FAILED,
    OWNER_CREATED,
    OWNER_DATA_ERROR,
    OWNER_END_SESSION_CONFIRM,
    OWNER_EXPIRES_AFTER,
    OWNER_HERO_COPY,
    OWNER_HIDE_LINK,
    OWNER_INVITES,
    OWNER_INVITE_LABEL,
    OWNER_INVITE_LABEL_PLACEHOLDER,
    OWNER_INVITE_LABEL_REQUIRED,
    OWNER_NEW_INVITE_LINK,
    OWNER_NEW_INVITE_LINK_COPY,
    OWNER_NORMAL_VIEW,
    OWNER_NORMAL_VIEW_COPY,
    OWNER_PANEL,
    OWNER_POLICY_COPY,
    OWNER_POLICY_TITLE,
    OWNER_REVOKE_CONFIRM,
    OWNER_REVOKE_FAILED,
    OWNER_INSTALLATION_HEADING,
    OWNER_INSTALLATION_SCOPE,
    OWNER_CREATED_BY,
    OWNER_NO_ACTIVE_INVITES,
    INVITE_TRAIL_STATE_ACTIVE,
    INVITE_TRAIL_STATE_KICKED,
    INVITE_TRAIL_STATE_BANNED,
    INVITE_TRAIL_STATE_DELETED,
    OWNER_ACCOUNTS_JOINED_WITH,
    OWNER_ACCOUNTS_NO_INVITE_ON_RECORD,
    OWNER_ACCOUNTS_PEOPLE_INVITED,
    OWNER_ACCOUNTS_NO_PEOPLE_INVITED,
    OWNER_ACCOUNTS_INVITED_THROUGH,
    OWNER_ACCOUNTS_OPEN_ACCOUNT,
    OWNER_REVEAL_LINK,
    OWNER_SESSION_DETAIL,
    OWNER_SERVER_CONTEXT_COPY,
    OWNER_SERVER_CONTEXT_LABEL,
    OWNER_SERVER_CONTEXT_TITLE,
    OWNER_TITLE,
    OWNER_UNLABELED_INVITE,
    OWNER_USES,
    OWNER_MAX_USES,
    SERVER_CREATE,
    SERVER_CREATE_FAILED,
    SERVER_CREATING,
    SERVER_LABEL,
    SERVER_NAME,
    SERVER_NAME_LENGTH,
    SERVER_NAME_REQUIRED,
    SERVER_RENAME,
    SERVER_RENAME_COPY,
    SERVER_RENAME_FAILED,
    SERVER_RENAMED,
    SERVER_DELETE,
    SERVER_DELETE_COPY,
    SERVER_DELETE_TITLE,
    SERVER_LAST_SERVER,
    SERVER_SWITCH_FAILED,
    SERVER_SWITCHER,
    OWNER_CLAIM_CHECKING,
    OWNER_CLAIM_CHECKING_COPY,
    OWNER_CLAIM_COPY,
    OWNER_CLAIM_INVALID,
    OWNER_CLAIM_INVALID_COPY,
    OWNER_CLAIM_LABEL,
    OWNER_CLAIM_TITLE,
    ROOM_CAMERA_RESERVED,
    ROOM_CAMERA_TILE,
    ROOM_CHAT_PLACEHOLDER,
    ROOM_DELETE_MESSAGE_CONFIRM,
    ROOM_EDITED_AT,
    ROOM_EMBED_TITLE,
    ROOM_PREVIEW_OFF,
    ROOM_PREVIEW_SHOW_ONCE,
    ROOM_PREVIEW_SETTINGS,
    ROOM_ACTIONS_FOR,
    ROOM_CHANNELS,
    ROOM_CHANNEL_ACTIONS,
    ROOM_DELETE_CHANNEL,
    ROOM_UNCATEGORIZED,
    ROOM_DELETE_COPY,
    ROOM_DELETE_TITLE,
    ROOM_LAST_ROOM,
    ROOM_GENERAL_TALK,
    ROOM_IN_LOBBY,
    ROOM_JOIN_VOICE,
    ROOM_JOIN_CURRENT_VOICE,
    ROOM_LOBBY_VOICE,
    MEMBER_MOVE_TO,
    MEMBER_MOVE_FAILED,
    ROOM_AFK_MUTED,
    PRESENCE_ONLINE,
    PRESENCE_IDLE,
    PRESENCE_OFFLINE,
    PRESENCE_DND,
    PRESENCE_INVISIBLE,
    PRESENCE_SET_STATUS,
    PRESENCE_STATUS_MENU,
    PRESENCE_DND_DESCRIPTION,
    PRESENCE_INVISIBLE_DESCRIPTION,
    PRESENCE_UNTIL,
    PRESENCE_FOR15M,
    PRESENCE_FOR1H,
    PRESENCE_FOR8H,
    PRESENCE_FOR24H,
    PRESENCE_FOR3D,
    PRESENCE_FOREVER,
    PRESENCE_DURATION_MENU,
    OWNER_AFK_TIMEOUT,
    OWNER_AFK_TIMEOUT_HINT,
    OWNER_AFK_TIMEOUT_MINUTES,
    OWNER_AFK_TIMEOUT_ONE_HOUR,
    OWNER_AFK_TIMEOUT_HOURS,
    OWNER_AFK_TIMEOUT_FAILED,
    OWNER_WELCOME_NOTICES,
    OWNER_WELCOME_NOTICES_HINT,
    OWNER_WELCOME_ROOM,
    OWNER_WELCOME_ROOM_TOP,
    OWNER_WELCOME_FAILED,
    ROOM_MESSAGE_COULD_NOT_SEND,
    ROOM_REPLY,
    ROOM_REPLY_TO,
    ROOM_REPLYING_TO,
    ROOM_REPLY_CANCEL,
    ROOM_REPLY_DELETED,
    ROOM_REPLY_JUMP_TO,
    ROOM_MESSAGE_NOT_SENT,
    ROOM_MESSAGE_RETRY,
    ROOM_MESSAGE_DISCARD,
    ROOM_MESSAGE_COULD_NOT_DELETE,
    ROOM_MESSAGE_COULD_NOT_DELETE_SESSION,
    ROOM_MESSAGE_LABEL,
    ROOM_MESSAGE_ACTIONS,
    CHAT_COPY_SELECTION,
    CHAT_COPY_TEXT,
    CHAT_COPY_FAILED,
    ROOM_MESSAGES,
    ROOM_NEW_MESSAGES,
    ROOM_NO_ACTIVE_VOICE,
    ROOM_NO_ACTIVE_VOICE_COPY,
    ROOM_NO_CAMERA,
    ROOM_NO_MESSAGES,
    ROOM_LOADING_MESSAGES,
    ROOM_NO_MESSAGES_COPY,
    ROOM_OPEN_CHAT,
    ROOM_PUSH_TO_MUTE,
    ROOM_ROOM_STATE,
    ROOM_SCREEN_RESERVED,
    ROOM_SCREEN_SHARE_AREA,
    ROOM_SOCKET_FALLBACK,
    ROOM_SOCKET_FALLBACK_COPY,
    ROOM_SUPPRESS_EMBED,
    ROOM_SUPPRESS_EMBED_CONFIRM,
    ROOM_SUPPRESS_EMBED_COPY,
    ROOM_SUPPRESS_EMBED_ERROR,
    ROOM_SUPPRESS_EMBED_TITLE,
    ROOM_TEXT_ROOMS,
    ROOM_TODAY,
    ROOM_VOICE_ROOMS,
    ROOM_WRITE_BEFORE_SENDING,
    SHELL_ACCOUNT_MENU,
    SHELL_COPY_MENTION_CODE,
    SHELL_MENTION_CODE_COPIED,
    SHELL_MENTION_CODE_COPY_FAILED,
    SHELL_EDIT_PROFILE,
    PROFILE_TITLE,
    PROFILE_PREVIEW_LABEL,
    PROFILE_PREVIEWING,
    PROFILE_ACCOUNT_NICKNAME,
    PROFILE_ACCOUNT_NICKNAME_HINT,
    PROFILE_SERVER_NICKNAMES,
    PROFILE_SERVER_NICKNAMES_HINT,
    PROFILE_NICKNAME_FOR,
    PROFILE_CLEAR_NICKNAME,
    UNSAVED_MESSAGE,
    PROFILE_UNSAVED_BLOCKED,
    UNSAVED_RESET,
    UNSAVED_SAVE,
    UNSAVED_SAVING,
    PROFILE_LOAD_FAILED,
    PROFILE_RETRY,
    PROFILE_NO_SERVERS,
    SHELL_LOCAL,
    SHELL_MEMBER_SESSION,
    SHELL_NO_VOICE,
    SHELL_OWNER_SESSION,
    SHELL_SKIP,
    SOCKET_CONNECTING,
    SOCKET_LIVE,
    SOCKET_OFFLINE,
    SOCKET_RECONNECTING,
    STATUS_CLAIMED,
    STATUS_DEAFENED,
    STATUS_DESKTOP,
    STATUS_CAMERA_ON,
    STATUS_MIC_MUTED,
    STATUS_ONE_USE_LEFT,
    STATUS_REVOKED,
    STATUS_SCREEN_SHARING,
    STATUS_SPEAKING,
    STATUS_EDITED,
    STATUS_USE_LEFT,
    MEMBER_ACTIONS_FOR,
    MEMBER_MUTE_SELF,
    MEMBER_UNMUTE_SELF,
    MEMBER_DEAFEN_SELF,
    MEMBER_UNDEAFEN_SELF,
    MEMBER_CHANGE_NICKNAME,
    MEMBER_DISCONNECT,
    MEMBER_DISCONNECT_TITLE,
    MEMBER_DISCONNECT_COPY,
    MEMBER_DISCONNECT_VOICE,
    MEMBER_KICK,
    MEMBER_KICK_TITLE,
    MEMBER_KICK_COPY,
    MEMBER_BAN,
    MEMBER_BAN_TITLE,
    MEMBER_BAN_COPY,
    MEMBER_UNBAN_TITLE,
    MEMBER_UNBAN_COPY,
    MEMBER_BOT_ROLE,
    SERVER_SETTINGS_ROLES,
    SERVER_SETTINGS_INVITES,
    SERVER_SETTINGS_BANS,
    SERVER_SETTINGS_BANNED_COUNT,
    SERVER_SETTINGS_ROLES_COLUMN,
    ROLES_COPY,
    ROLES_CREATE,
    ROLES_NEW_ROLE_NAME,
    ROLES_MEMBER_COUNT,
    ROLES_MEMBER_COUNT_ONE,
    ROLES_EDIT,
    ROLES_MOVE_UP,
    ROLES_MOVE_DOWN,
    ROLES_DRAG_HINT,
    ROLES_BACK,
    ROLES_LIST,
    ROLES_TAB_DISPLAY,
    ROLES_TAB_PERMISSIONS,
    ROLES_TAB_MEMBERS,
    ROLES_NAME,
    ROLES_COLOR,
    ROLES_NO_COLOR,
    ROLES_COLOR_RED,
    ROLES_COLOR_ORANGE,
    ROLES_COLOR_GOLD,
    ROLES_COLOR_GREEN,
    ROLES_COLOR_TEAL,
    ROLES_COLOR_BLUE,
    ROLES_COLOR_INDIGO,
    ROLES_COLOR_PURPLE,
    ROLES_COLOR_PINK,
    ROLES_COLOR_GREY,
    ROLES_SEPARATE,
    ROLES_DELETE,
    ROLES_DELETE_TITLE,
    ROLES_DELETE_COPY,
    ROLES_SEARCH_PERMISSIONS,
    ROLES_NO_PERMISSION_MATCH,
    ROLES_CLEAR_PERMISSIONS,
    ROLES_ADD_MEMBER,
    ROLES_ADD_MEMBER_CHOOSE,
    ROLES_REMOVE_MEMBER,
    ROLES_NO_MEMBERS,
    ROLES_LOCKED_OWNER_ONLY,
    ROLES_LOCKED_BELOW_YOURS,
    ROLES_ADMINISTRATOR_OWNER_ONLY,
    ROLES_NOT_HELD,
    ROLES_EVERYONE_NOTE,
    ROLES_NAME_LENGTH,
    ROLES_LIMIT_REACHED,
    ROLES_SAVE_FAILED,
    PERMISSION_CREATE_INVITES,
    PERMISSION_CREATE_INVITES_HINT,
    PERMISSION_MANAGE_CHANNELS,
    PERMISSION_MANAGE_CHANNELS_HINT,
    PERMISSION_MANAGE_SERVER,
    PERMISSION_MANAGE_SERVER_HINT,
    PERMISSION_MANAGE_ROLES,
    PERMISSION_MANAGE_ROLES_HINT,
    PERMISSION_MANAGE_MEMBERS,
    PERMISSION_MANAGE_MEMBERS_HINT,
    PERMISSION_VOICE_MODERATION,
    PERMISSION_VOICE_MODERATION_HINT,
    PERMISSION_MOVE_MEMBERS,
    PERMISSION_MOVE_MEMBERS_HINT,
    PERMISSION_MANAGE_MESSAGES,
    PERMISSION_MANAGE_MESSAGES_HINT,
    PERMISSION_MANAGE_INVITES,
    PERMISSION_MANAGE_INVITES_HINT,
    PERMISSION_VIEW_AUDIT_LOG,
    PERMISSION_VIEW_AUDIT_LOG_HINT,
    SERVER_SETTINGS_AUDIT_LOG,
    AUDIT_LOG_COPY,
    AUDIT_LOG_EMPTY,
    AUDIT_LOG_EMPTY_COPY,
    AUDIT_LOG_EMPTY_FILTERED,
    AUDIT_LOG_FILTER_MEMBER,
    AUDIT_LOG_FILTER_ACTION,
    AUDIT_LOG_ALL_MEMBERS,
    AUDIT_LOG_ALL_ACTIONS,
    AUDIT_LOG_LOAD_MORE,
    AUDIT_LOG_LOAD_FAILED,
    AUDIT_SOMEONE,
    AUDIT_PRIVATE_CHANNEL,
    AUDIT_A_CHANNEL,
    AUDIT_AFK_NEVER,
    AUDIT_MINUTES,
    AUDIT_NICKNAME_RESET,
    AUDIT_CHANGE_NAME,
    AUDIT_CHANGE_COLOR,
    AUDIT_CHANGE_SEPARATE,
    AUDIT_PERMISSIONS_ADDED,
    AUDIT_PERMISSIONS_REMOVED,
    AUDIT_SERVER_CREATED,
    AUDIT_SERVER_RENAMED,
    AUDIT_SERVER_RENAMED_FROM,
    AUDIT_SERVER_AFK_CHANGED,
    AUDIT_SERVER_WELCOME_CHANGED,
    AUDIT_SERVER_WELCOME_ON,
    AUDIT_SERVER_WELCOME_OFF,
    AUDIT_ROOM_CREATED,
    AUDIT_ROOM_RENAMED,
    AUDIT_ROOM_RENAMED_FROM,
    AUDIT_ROOM_ACCESS_CHANGED,
    AUDIT_ROOM_MADE_PRIVATE,
    AUDIT_ROOM_MADE_PUBLIC,
    AUDIT_ROOM_DELETED,
    AUDIT_CATEGORY_CREATED,
    AUDIT_CATEGORY_RENAMED,
    AUDIT_CATEGORY_RENAMED_FROM,
    AUDIT_CATEGORY_DELETED,
    AUDIT_ROLE_CREATED,
    AUDIT_ROLE_UPDATED,
    AUDIT_ROLE_REORDERED,
    AUDIT_ROLE_DELETED,
    AUDIT_ROLE_GIVEN,
    AUDIT_ROLE_REMOVED,
    AUDIT_NICKNAME_CHANGED,
    AUDIT_NICKNAME_CHANGED_OWN,
    AUDIT_MEMBER_KICKED,
    AUDIT_MEMBER_BANNED,
    AUDIT_MEMBER_UNBANNED,
    AUDIT_VOICE_MODERATED,
    AUDIT_VOICE_MODERATION_ON,
    AUDIT_VOICE_MODERATION_OFF,
    AUDIT_VOICE_DISCONNECTED,
    AUDIT_VOICE_MOVED,
    AUDIT_MESSAGE_DELETED,
    AUDIT_MESSAGE_PINNED,
    AUDIT_MESSAGE_UNPINNED,
    AUDIT_INVITE_CREATED,
    AUDIT_INVITE_USED,
    AUDIT_INVITE_REVOKED,
    AUDIT_BOT_CREATED,
    AUDIT_FILTER_SERVER_CREATED,
    AUDIT_FILTER_SERVER_RENAMED,
    AUDIT_FILTER_SERVER_AFK_CHANGED,
    AUDIT_FILTER_SERVER_WELCOME_CHANGED,
    AUDIT_FILTER_ROOM_CREATED,
    AUDIT_FILTER_ROOM_RENAMED,
    AUDIT_FILTER_ROOM_ACCESS_CHANGED,
    AUDIT_FILTER_ROOM_DELETED,
    AUDIT_FILTER_CATEGORY_CREATED,
    AUDIT_FILTER_CATEGORY_RENAMED,
    AUDIT_FILTER_CATEGORY_DELETED,
    AUDIT_FILTER_ROLE_CREATED,
    AUDIT_FILTER_ROLE_UPDATED,
    AUDIT_FILTER_ROLE_REORDERED,
    AUDIT_FILTER_ROLE_DELETED,
    AUDIT_FILTER_ROLE_GIVEN,
    AUDIT_FILTER_ROLE_REMOVED,
    AUDIT_FILTER_NICKNAME_CHANGED,
    AUDIT_FILTER_MEMBER_KICKED,
    AUDIT_FILTER_MEMBER_BANNED,
    AUDIT_FILTER_MEMBER_UNBANNED,
    AUDIT_FILTER_VOICE_MODERATED,
    AUDIT_FILTER_VOICE_DISCONNECTED,
    AUDIT_FILTER_VOICE_MOVED,
    AUDIT_FILTER_MESSAGE_DELETED,
    AUDIT_FILTER_MESSAGE_PINNED,
    AUDIT_FILTER_MESSAGE_UNPINNED,
    AUDIT_FILTER_INVITE_CREATED,
    AUDIT_FILTER_INVITE_USED,
    AUDIT_FILTER_INVITE_REVOKED,
    AUDIT_FILTER_BOT_CREATED,
    PERMISSION_ADMINISTRATOR,
    PERMISSION_ADMINISTRATOR_HINT,
    SERVER_SETTINGS_TITLE,
    SERVER_SETTINGS_TITLE_FOR,
    SERVER_SETTINGS_OVERVIEW,
    SERVER_SETTINGS_MEMBERS,
    SERVER_SETTINGS_ACCESS_LINKS,
    SERVER_SETTINGS_DELETE_SERVER,
    SERVER_SETTINGS_UNSAVED_BLOCKED,
    SERVER_SETTINGS_OWNER_HEADING,
    SERVER_SETTINGS_BACK,
    SERVER_SETTINGS_MEMBER_COUNTS,
    SERVER_SETTINGS_ACTIVE_INVITES,
    SERVER_SETTINGS_ACCESS_LINKS_COPY,
    SERVER_SETTINGS_ACCESS_LINKS_EMPTY,
    SERVER_SETTINGS_ACCESS_LINK_FOR,
    SERVER_MENU_LABEL,
    SERVER_MENU_INVITE,
    SERVER_MENU_CREATE_CHANNEL,
    SERVER_MENU_CREATE_CATEGORY,
    OWNER_INSTALLATION_OVERVIEW,
    OWNER_INSTALLATION_COPY,
    MEMBER_ROLES,
    MEMBER_ROLE_GROUP,
    MEMBER_ROLES_FOR,
    ROLE_EVERYONE,
    ROLE_ADMIN,
    ROLE_RECRUITER,
    ROLE_LOCK_EVERYONE,
    ROLE_LOCK_OWNER_ONLY,
    ROLE_LOCK_BELOW_YOURS,
    MEMBER_NICKNAME_LABEL,
    MEMBER_NICKNAME_UPDATED,
    MEMBER_NICKNAME_UPDATE_FAILED,
    MEMBER_NICKNAME_LENGTH,
    MEMBER_SERVER_OWNER,
    MEMBER_OWNER_MUTE,
    MEMBER_OWNER_UNMUTE,
    MEMBER_OWNER_DEAFEN,
    MEMBER_OWNER_UNDEAFEN,
    MEMBER_OWNER_MUTED,
    MEMBER_OWNER_DEAFENED,
    VOICE_MEMBER_VOLUME,
    VOICE_MOVE_TITLE,
    VOICE_MOVE_COPY,
    VOICE_MOVE_CONFIRM,
    VOICE_LIVE_READY,
    VOICE_LIVE_READY_COPY,
    VOICE_WATCH_STREAM,
    VOICE_CALL_UNDER_MINUTE,
    VOICE_CALL_ONE_MINUTE,
    VOICE_CALL_MINUTES,
    VOICE_UNWATCH_STREAM,
    VOICE_STREAM_OPTIONS,
    VOICE_UNWATCH_FAILED,
    VOICE_QUALITY_SAVE_FAILED,
    VOICE_WATCH_USER_STREAM,
    VOICE_ADD_TO_STAGE,
    VOICE_CHOOSE_SOURCE,
    VOICE_CHOOSE_SOURCE_COPY,
    VOICE_CONNECTING,
    VOICE_RECONNECTING,
    VOICE_RETRY,
    VOICE_REMOVE_FROM_STAGE,
    VOICE_SOURCE_UNAVAILABLE,
    VOICE_SOURCES,
    VOICE_SOURCES_COPY,
    VOICE_STAGE,
    VOICE_SCREEN_VOLUME,
    MUSIC_TITLE,
    MUSIC_INPUT_LABEL,
    MUSIC_INPUT_PLACEHOLDER,
    MUSIC_ADD,
    MUSIC_PLAY,
    MUSIC_PAUSE,
    MUSIC_SKIP,
    MUSIC_REMOVE,
    MUSIC_REMOVE_TRACK,
    MUSIC_LEAVE,
    MUSIC_MUTED,
    MUSIC_SUMMONING,
    MUSIC_QUEUED,
    MUSIC_RESULTS,
    MUSIC_RESULTS_FOUND,
    MUSIC_RESULTS_EMPTY,
    MUSIC_CHOOSE_RESULT,
    MUSIC_CHOOSE_RESULT_UNKNOWN,
    MUSIC_CHOOSE_CLOSEST,
    MUSIC_CLOSEST,
    MUSIC_QUEUE,
    MUSIC_QUEUE_EMPTY,
    MUSIC_WIDGET_HINT,
    MUSIC_NOW_PLAYING,
    MUSIC_PAUSED_TRACK,
    MUSIC_UP_NEXT,
    MUSIC_QUEUE_POSITION,
    MUSIC_REQUESTED_BY,
    MUSIC_REQUESTER_UNKNOWN,
    MUSIC_LOG,
    MUSIC_LOG_ADDED,
    MUSIC_LOG_SKIPPED,
    MUSIC_LOG_REMOVED,
    MUSIC_LOG_PAUSED,
    MUSIC_LOG_RESUMED,
    MUSIC_LOG_FAILED_UNAVAILABLE,
    MUSIC_LOG_FAILED_SOURCE,
    MUSIC_LOG_FAILED_BOT,
    MUSIC_LOG_TRACK_UNKNOWN,
    MUSIC_ERROR_QUEUE_FULL,
    MUSIC_ERROR_OFFLINE,
    MUSIC_ERROR_MISSING,
    MUSIC_ERROR_AFK,
    MUSIC_ERROR_NOT_IN_ROOM,
    MUSIC_ERROR_ROOM,
    MUSIC_ERROR_LINK,
    MUSIC_ERROR_UNAVAILABLE,
    MUSIC_ERROR_LIVE,
    MUSIC_ERROR_TOO_LONG,
    MUSIC_ERROR_SOURCE,
    MUSIC_ERROR_TIMEOUT,
    MUSIC_ERROR_BOT,
    VOICE_WATCH,
    AUDIO_TITLE,
    AUDIO_MICROPHONE,
    AUDIO_OUTPUT,
    AUDIO_SYSTEM_DEFAULT,
    AUDIO_INPUT_UNAVAILABLE,
    AUDIO_BROWSER_CONTROLLED,
    AUDIO_ENABLE_PLAYBACK,
    AUDIO_PLAYBACK_BLOCKED,
    AUDIO_REFRESH,
    AUDIO_UNAVAILABLE,
    AUDIO_INPUT_VOLUME,
    AUDIO_OUTPUT_VOLUME,
    AUDIO_NOISE_SUPPRESSION,
    AUDIO_NOISE_SUPPRESSION_HINT,
    AUDIO_NOISE_SUPPRESSION_UNSUPPORTED,
    AUDIO_NOTIFICATION_SOUNDS,
    AUDIO_NOTIFICATION_SOUNDS_HINT,
    AUDIO_NOTIFICATION_VOLUME,
    AUDIO_NOTIFICATION_VOICE,
    AUDIO_NOTIFICATION_MESSAGE,
    AUDIO_NOTIFICATION_CONNECTION,
    AUDIO_START_TEST,
    AUDIO_STOP_TEST,
    AUDIO_TEST_HINT,
    AUDIO_TEST_PERMISSION,
    DESKTOP_NOTIFICATIONS_DELIVERY,
    DESKTOP_NOTIFICATIONS_WINDOWS_DELIVERY,
    DESKTOP_NOTIFICATIONS_COMPATIBILITY_DELIVERY,
    DESKTOP_NOTIFICATIONS_TITLE,
    DESKTOP_NOTIFICATIONS_ENABLE,
    DESKTOP_NOTIFICATIONS_HINT,
    DESKTOP_NOTIFICATIONS_ON,
    DESKTOP_NOTIFICATIONS_OFF,
    DESKTOP_NOTIFICATIONS_DENIED,
    DESKTOP_NOTIFICATIONS_UNAVAILABLE,
    DESKTOP_SETTINGS_MICROPHONE_RESET,
    DESKTOP_SETTINGS_CAMERA_RESET,
    DESKTOP_SETTINGS_PERMISSION_RESET_HINT,
    DESKTOP_SETTINGS_MICROPHONE_RESET_DONE,
    DESKTOP_SETTINGS_CAMERA_RESET_DONE,
    DESKTOP_SETTINGS_PERMISSION_RESET_FAILED,
    DESKTOP_NOTIFICATIONS_RESET,
    DESKTOP_NOTIFICATIONS_RESET_FAILED,
    DESKTOP_NOTIFICATIONS_RESET_DONE,
    DESKTOP_NOTIFICATIONS_SAVE_FAILED,
    DESKTOP_NOTIFICATIONS_MESSAGE,
    DESKTOP_NOTIFICATIONS_PEER_JOINED,
    DESKTOP_NOTIFICATIONS_PEER_LEFT,
    DESKTOP_NOTIFICATIONS_SCREEN_STARTED,
    DESKTOP_NOTIFICATIONS_SCREEN_STOPPED,
    DESKTOP_NOTIFICATIONS_CONNECTION_LOST,
    DESKTOP_NOTIFICATIONS_CONNECTION_RESTORED,
    AUDIO_MICROPHONE_TEST_ERROR_TITLE,
    AUDIO_CLOSE_SETTINGS,
    VOICE_NO_SCREEN_AUDIO,
    ACCESS_CLAIM_INVALID,
    ACCESS_CLAIM_INVALID_COPY,
    ACCESS_CLAIM_RESTORING,
    ACCESS_CLAIM_RESTORING_COPY,
    AUTH_SIGN_OUT_COPY,
    AUTH_SIGN_OUT_TITLE,
    CHANNEL_CREATE,
    CHANNEL_CREATE_TEXT,
    CHANNEL_CREATE_VOICE,
    CHANNEL_CREATING,
    CHANNEL_CREATE_IN_CATEGORY,
    CHANNEL_CREATE_FAILED,
    CHANNEL_DRAG_HANDLE,
    CHANNEL_LAYOUT_FAILED,
    CHANNEL_MOVE_DOWN,
    CHANNEL_MOVE_TO,
    CHANNEL_MOVE_UP,
    CHANNEL_NAME_TOO_SHORT,
    CHANNEL_TEXT_NAME,
    CHANNEL_TYPE,
    CHANNEL_TYPE_TEXT,
    CHANNEL_TYPE_VOICE,
    CHANNEL_VOICE_NAME,
    ORGANIZER_BACK,
    ORGANIZER_CHOOSE_CATEGORY,
    ORGANIZER_CHOOSE_CHANNEL,
    ORGANIZER_CREATE_CATEGORY_TITLE,
    ORGANIZER_CREATE_CHANNEL_TITLE,
    ORGANIZER_CREATE_TITLE,
    ORGANIZER_NEXT,
    ORGANIZER_ACCESS_COPY,
    CATEGORY_ACTIONS_FOR,
    CATEGORY_COLLAPSE,
    CATEGORY_CREATE,
    CATEGORY_CREATE_CHANNEL_IN,
    CATEGORY_CREATE_FAILED,
    CATEGORY_DELETE,
    CATEGORY_DELETE_COPY,
    CATEGORY_DELETE_FAILED,
    CATEGORY_DELETE_TITLE,
    CATEGORY_DRAG_HANDLE,
    CATEGORY_EXPAND,
    CATEGORY_NAME,
    CATEGORY_RENAME,
    CATEGORY_RENAME_FAILED,
    CATEGORY_MOVE_DOWN,
    CATEGORY_MOVE_UP,
    COMMON_EXIT_FULLSCREEN,
    INVITE_NICKNAME_PLACEHOLDER,
    ROOM_DELETE_MESSAGE_COPY,
    ROOM_TEXT_ROOM,
    AUDIO_ERROR_LOAD,
    AUDIO_ERROR_OUTPUT_CHANGE,
    AUDIO_ERROR_OUTPUT_RESTORE,
    AUDIO_ERROR_UNAVAILABLE,
    VOICE_ERROR_CAMERA,
    VOICE_ERROR_CAMERA_BLOCKED_DESKTOP,
    VOICE_ERROR_CAMERA_MISSING,
    VOICE_ERROR_CAMERA_PERMISSION_DENIED,
    VOICE_ERROR_CAMERA_UNAVAILABLE,
    VOICE_ERROR_DEAFEN_STATE,
    VOICE_ERROR_JOIN,
    VOICE_ERROR_MICROPHONE_DISCONNECTED,
    VOICE_ERROR_MICROPHONE_BLOCKED_DESKTOP,
    VOICE_ERROR_MICROPHONE_MISSING,
    VOICE_ERROR_MICROPHONE_PERMISSION_DENIED,
    VOICE_ERROR_MICROPHONE_PERMISSION_REQUIRED,
    VOICE_ERROR_MICROPHONE_UNAVAILABLE,
    VOICE_ERROR_MICROPHONE_REOPEN,
    VOICE_ERROR_RECOVER_PEER,
    VOICE_ERROR_REFRESH_PEER,
    VOICE_ERROR_RESTORE_STREAM,
    VOICE_ERROR_RESTORE_VOICE,
    VOICE_ERROR_RTC_CONFIG,
    VOICE_ERROR_RTC_CONFIG_UNAVAILABLE,
    VOICE_ERROR_SCREEN_SHARE,
    VOICE_ERROR_SCREEN_SHARE_PERMISSION_DENIED,
    VOICE_ERROR_SIGNAL,
    VOICE_ERROR_SOCKET_DISCONNECTED,
    VOICE_ERROR_START_PEER,
    VOICE_ERROR_UPDATE_MEDIA,
    VOICE_ERROR_VISUAL_LIMIT,
    SYSTEM_LOADING_APP,
    SYSTEM_CHECK_BACKEND,
    SYSTEM_CHECKING_SESSION,
    SYSTEM_COULD_NOT_START,
    SYSTEM_LOADING_VOXLY,
];
