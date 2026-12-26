import type {
  AfkTimeoutMinutes,
  ServerWelcomeSettings,
  CategorySummary,
  MusicCommand,
  MusicControlAck,
  MusicQueueState,
  PresenceChoiceRequest,
  PresenceChoiceState,
  PresenceUser,
  PublicUser,
  RoleSummary,
  RoomAccessUpdate,
  RoomSummary,
  ServerRoomLayout,
  VisualTarget,
  VoiceModerationState,
  VoiceSnapshot
} from "@voxly/shared";
import { type AudioLevels } from "../lib/audioLevels.js";
import type { RoomHistory } from "../lib/channelState.js";
import { type LanguageCode, type TranslationKey, type VoiceErrorKey } from "../lib/i18n.js";
import type { UseAudioDevicesResult } from "../lib/useAudioDevices.js";
import type { VoiceQuality } from "../lib/useVoiceQuality.js";
import type { NotificationSoundPreferences } from "../lib/notificationSounds.js";
import type { ExternalPreviewPreferences } from "../lib/externalPreviewPreferences.js";
import type { MessageEmbedProvider } from "../lib/messageEmbeds.js";
import type { TimeFormatPreference } from "../lib/timeFormat.js";
import type { MicrophoneTestError } from "../lib/useMicrophoneTest.js";
import { type VoiceControls } from "../lib/voiceControls.js";
import { type PeerConnectionState } from "../lib/voiceNegotiation.js";
import type { ChannelsByServer } from "../lib/serverChannels.js";
import type { VisualSubscriptionResult } from "../lib/voiceRecovery.js";
import { type RemoteStreamState } from "../lib/voiceStreams.js";
import type { AppConfigResponse, ServerSummary } from "../types.js";

export type Route =
  | { name: "landing" }
  | { name: "invite"; token: string; launchId?: string }
  | { name: "owner-claim"; token: string }
  | { name: "link-device" }
  | { name: "desktop-verify"; id: string }
  | { name: "desktop-start" }
  | { name: "recover" }
  | { name: "access-claim"; token: string }
  | { name: "text"; serverId: string; roomId: string }
  | { name: "voice"; serverId: string; roomId: string }
  | { name: "owner"; serverId: string };
export type LoadState = "loading" | "ready" | "error";
export type ThemeChoice = "auto" | "light" | "dark";
export type Drawer = "channels" | "members" | null;
export type MemberAction = "disconnect" | "ban" | "kick";
export type Translate = (key: TranslationKey, values?: Record<string, string | number>) => string;
export type LiveWatchRequest = { serverId: string; roomId: string; publisherUserId: string; nickname: string };
export type VoiceJoinRequest = { microphoneEnabled?: boolean; visualTargets?: VisualTarget[] };

export interface ShellModel {
  user: PublicUser;
  currentNickname: string;
  route: Route;
  servers: ServerSummary[];
  activeServerId: string;
  rooms: { text: RoomSummary[]; voice: RoomSummary[] };
  categories: CategorySummary[];
  uncategorizedPosition: number;
  onlineUsers: PresenceUser[];
  /** The Status this member picked; others see its effect through `onlineUsers`. */
  presenceChoice: PresenceChoiceState;
  serverMembers: PresenceUser[];
  /** The active Server's Roles, highest first. */
  serverRoles: RoleSummary[];
  socketState: "connecting" | "live" | "reconnecting" | "offline";
  /** Whether the server answers its probes; the socket can stay "live" while it does not. */
  serverAnswering: boolean;
  voiceQuality: VoiceQuality;
  screenConnectionWarnings: Record<string, boolean>;
  /** Received picture height per sharer, for the quality badge. */
  screenHeights: Record<string, number>;
  activeVoiceRoomId: string | null;
  controls: VoiceControls;
  voiceModeration: VoiceModerationState;
  /** The active voice room closes the microphone for everyone in it. */
  micLockedByRoom: boolean;
  microphoneHealthWarning?: boolean;
  appConfig: AppConfigResponse;
  voiceError: VoiceErrorKey | "";
  voiceErrorRevision: number;
  /** Why voice ended when the member did not end it themselves. Not a failure. */
  voiceNotice: TranslationKey | "";
  voiceNoticeRevision: number;
  visualTargets: VisualTarget[];
  voiceSnapshots: Record<string, VoiceSnapshot>;
  /** Every loaded Server's channel list, which the workspace rail's voice badges read. */
  channelsByServer: ChannelsByServer;
  /** When each room's running Call began, on this browser's monotonic clock. */
  callStarts: Record<string, number>;
  /**
   * The Queue each voice room's Music bot last published, keyed by room. The
   * bot is the single source of truth for it; nothing in the browser writes
   * here except the delivery of `music:queue`.
   */
  musicQueues: Record<string, MusicQueueState>;
  remoteStreams: RemoteStreamState[];
  peerConnectionStates: Record<string, PeerConnectionState>;
  screenPlaybackStates?: Record<string, import("../lib/screenRecovery.js").ScreenPlaybackStatus>;
  localPreviews: Array<{ kind: "camera" | "screen"; stream: MediaStream }>;
  memberVolumes: Record<string, number>;
  screenVolumes: Record<string, number>;
  /** What each channel row shows: an unread marker, a Mention count, and whether it is muted. */
  roomIndicators: Record<string, import("../lib/serverNotifications.js").RoomIndicator>;
  /** Each channel's own notification settings, as the server reported them. */
  roomNotificationStates: Record<string, import("@voxly/shared").RoomUnreadState>;
  serverNotificationState: import("@voxly/shared").NotificationStateResponse | null;
  serverNotificationTime: number;
  serverNotificationError: boolean;
  roomHistory: RoomHistory;
  pendingLiveWatch: LiveWatchRequest | null;
  audioDevices: UseAudioDevicesResult;
  audioLevels: AudioLevels;
  noiseSuppression: boolean;
  noiseSuppressionSupported: boolean;
  notificationSounds: NotificationSoundPreferences;
  deletionRequestRevision: number;
  externalPreviews: ExternalPreviewPreferences;
  microphoneTestActive: boolean;
  microphoneTestError: MicrophoneTestError;
  microphoneTestErrorOccurrences: number;
  microphoneTestErrorRevision: number;
  drawer: Drawer;
  theme: ThemeChoice;
  timeFormat: TimeFormatPreference;
  /** Whether text channels show the member panel beside the messages on a wide screen. */
  memberPanelOpen: boolean;
  language: LanguageCode;
  t: Translate;
  currentRoom: RoomSummary | undefined;
}

export interface ShellActions {
  onScreenPlaybackReady?: (publisherId: string, track: MediaStreamTrack) => void;
  onRetryScreenPlayback?: (publisherId: string) => void;
  onServerNotificationSettingsChange(
    serverId: string,
    setting: import("@voxly/shared").ServerNotificationSettingsRequest
  ): Promise<void>;
  onRoomNotificationSettingsChange(
    roomId: string,
    setting: import("@voxly/shared").RoomNotificationSettingsRequest
  ): Promise<void>;
  onMarkRoomRead(roomId: string): Promise<void>;
  onNavigate: (path: string) => void;
  onPresenceChoiceChange: (request: PresenceChoiceRequest) => void;
  onSelectServer: (serverId: string) => Promise<void>;
  onCreateServer: (name: string) => Promise<void>;
  onUpdateServerName: (name: string) => Promise<ServerSummary>;
  onSetAfkTimeout: (minutes: AfkTimeoutMinutes) => Promise<void>;
  onSetWelcome: (settings: ServerWelcomeSettings) => Promise<void>;
  onCreateRoom: (
    name: string,
    kind: "text" | "voice",
    categoryId?: string | null,
    access?: RoomAccessUpdate
  ) => Promise<void>;
  onCreateCategory: (name: string) => Promise<void>;
  onRenameCategory: (categoryId: string, name: string) => Promise<void>;
  onDeleteCategory: (categoryId: string) => Promise<void>;
  onSaveRoomLayout: (layout: ServerRoomLayout) => Promise<void>;
  onRenameRoom: (roomId: string, name: string) => Promise<void>;
  onUpdateRoomAccess: (roomId: string, access: RoomAccessUpdate) => Promise<void>;
  onDeleteRoom: (roomId: string) => Promise<void>;
  onDeleteServer: () => Promise<void>;
  onModerateMember: (userId: string, action: "ban" | "unban" | "kick") => Promise<void>;
  onVoiceModeration: (
    userId: string,
    moderation: Partial<VoiceModerationState>
  ) => Promise<{ moderation: VoiceModerationState }>;
  onUpdateMemberNickname: (userId: string, nickname: string) => Promise<PresenceUser>;
  /** Sets or, with `null`, clears your own nickname on any server you belong to. */
  onUpdateOwnNickname: (serverId: string, nickname: string | null) => Promise<PresenceUser>;
  /** Gives (`true`) or removes (`false`) one Role on a member of the active Server. */
  onSetMemberRole: (userId: string, roleId: string, give: boolean) => Promise<PresenceUser>;
  onCreateRole: (name: string) => Promise<RoleSummary>;
  onUpdateRole: (roleId: string, change: import("@voxly/shared").RoleChange) => Promise<RoleSummary>;
  /** The movable Roles of the active Server, top first. */
  onReorderRoles: (roleIds: string[]) => Promise<void>;
  onDeleteRole: (roleId: string) => Promise<void>;
  onDisconnectMember: (roomId: string, userId: string) => Promise<void>;
  onMoveMember: (userId: string, roomId: string) => void;
  onDrawerChange: (drawer: Drawer) => void;
  onThemeChange: (theme: ThemeChoice) => void;
  onTimeFormatChange: (timeFormat: TimeFormatPreference) => void;
  onMemberPanelOpenChange: (open: boolean) => void;
  onLanguageChange: (language: LanguageCode) => void;
  onJoinVoice: (roomId: string, options?: VoiceJoinRequest) => Promise<boolean>;
  onWatchLive: (request: LiveWatchRequest) => void;
  onLiveWatchHandled: () => void;
  onRequestVoiceSnapshot: (roomId: string) => void;
  onSetVisualSubscriptions: (targets: VisualTarget[]) => Promise<VisualSubscriptionResult>;
  onMusicControl: (roomId: string, command: MusicCommand) => Promise<MusicControlAck>;
  onMemberVolumeChange: (userId: string, volume: number) => void;
  onScreenVolumeChange: (streamId: string, volume: number) => void;
  onInputVolumeChange: (volume: number) => void;
  onOutputVolumeChange: (volume: number) => void;
  onNoiseSuppressionChange: (enabled: boolean) => void;
  onNotificationSoundsChange: (patch: Partial<NotificationSoundPreferences>) => void;
  onExternalPreviewChange: (provider: MessageEmbedProvider, enabled: boolean) => void;
  onToggleMicrophoneTest: () => Promise<void>;
  onCloseAudioSettings: () => void;
  onToggleControl: (key: keyof VoiceControls) => void;
  onLeaveVoice: () => void;
  onLogout: () => Promise<void>;
}

export interface VoiceChromeModel extends Pick<
  ShellModel,
  | "activeVoiceRoomId"
  | "controls"
  | "voiceModeration"
  | "voiceError"
  | "voiceErrorRevision"
  | "voiceNotice"
  | "voiceNoticeRevision"
  | "visualTargets"
  | "voiceSnapshots"
  | "musicQueues"
  | "remoteStreams"
  | "peerConnectionStates"
  | "screenPlaybackStates"
  | "localPreviews"
  | "memberVolumes"
  | "screenVolumes"
  | "pendingLiveWatch"
  | "audioDevices"
  | "audioLevels"
  | "microphoneTestActive"
  | "microphoneTestError"
  | "microphoneTestErrorOccurrences"
  | "microphoneTestErrorRevision"
> {}
