import type { VisualTarget } from "@voxly/shared";
import type { TranslationKey } from "../../lib/i18n.js";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { serverPath } from "../../app/navigation.js";
import { initial, presenceFromUser } from "../../app/presentation.js";
import type { LiveWatchRequest, ShellActions, ShellModel, VoiceChromeModel } from "../../app/types.js";
import { EmptyState, RoomHeader } from "../../components/ui/Primitives.js";
import { resolveRememberedRoom } from "../../lib/channelState.js";
import { isViewingOwnCall } from "../../lib/viewedCall.js";
import { connectionStatusFor } from "../../lib/voiceNegotiation.js";
import { visualTargetKey } from "../../lib/voiceResume.js";
import { participantsForViewedRoom, remoteStreamKey } from "../../lib/voiceStreams.js";
import { CallControls, type CallControlsProps } from "../../components/shell/CallControls.js";
import { StageMemberActions } from "../../components/shell/StageMemberActions.js";
import { countPeople } from "../../lib/memberDirectory.js";
import { stageClickAction, stageTileSelection } from "./stageTileSelection.js";
import { StreamTile } from "./StreamTile.js";
import { useCallScene } from "./useCallScene.js";
import { combineOutputVolume } from "../../lib/audioLevels.js";
import { DEFAULT_VOLUME_PERCENT } from "../../lib/voiceVolume.js";
import { MusicPanel } from "./MusicPanel.js";
import { RemoteAudio, RemoteVideo, VoiceStatusBadges, type StageSource } from "./VoicePresentation.js";

type VoiceRoomProps = Pick<
  ShellModel,
  | "user"
  | "currentNickname"
  | "route"
  | "activeServerId"
  | "rooms"
  | "socketState"
  | "roomHistory"
  | "t"
  | "currentRoom"
  | "screenConnectionWarnings"
  | "screenHeights"
  | "voiceError"
  | "voiceErrorRevision"
> &
  CallControlsProps &
  Pick<
    VoiceChromeModel,
    | "activeVoiceRoomId"
    | "controls"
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
    | "audioLevels"
  > &
  Pick<
    ShellActions,
    | "onNavigate"
    | "onJoinVoice"
    | "onWatchLive"
    | "onLiveWatchHandled"
    | "onRequestVoiceSnapshot"
    | "onSetVisualSubscriptions"
    | "onMemberVolumeChange"
    | "onScreenVolumeChange"
    | "onMusicControl"
    | "onScreenPlaybackReady"
    | "onRetryScreenPlayback"
  >;

export function VoiceRoomScreen(props: VoiceRoomProps) {
  const { visualTargets, onSetVisualSubscriptions } = props;
  const [localStageKeys, setLocalStageKeys] = useState<string[]>([]);
  const [screenStageKeys, setScreenStageKeys] = useState<string[]>([]);
  const [suppressedKeys, setSuppressedKeys] = useState<Set<string>>(new Set());
  const suppressedRef = useRef(suppressedKeys);
  suppressedRef.current = suppressedKeys;
  const [focusedSourceKey, setFocusedSourceKey] = useState<string | null>(null);
  const [peopleHidden, setPeopleHidden] = useState(false);
  const [stageStatus, setStageStatus] = useState("");
  const [selectionPending, setSelectionPending] = useState(false);
  const selectionPendingRef = useRef(false);
  const liveWatchAttemptRef = useRef<LiveWatchRequest | null>(null);
  const latestWatch = useRef(props.pendingLiveWatch);
  latestWatch.current = props.pendingLiveWatch;
  const tileButtons = useRef(new Map<string, HTMLButtonElement>());
  const viewedRoomId =
    props.currentRoom?.id ?? (props.route.name === "voice" ? props.route.roomId : props.activeVoiceRoomId);
  const viewedSnapshot = viewedRoomId ? props.voiceSnapshots[viewedRoomId] : undefined;
  const snapshotMembers = viewedSnapshot?.members ?? [];
  const participants = participantsForViewedRoom(
    viewedSnapshot,
    viewedRoomId,
    props.activeVoiceRoomId,
    presenceFromUser(props.user, props.currentNickname)
  );
  const connectedCount = countPeople(participants);
  const inViewedVoiceRoom = isViewingOwnCall(viewedRoomId, props.activeVoiceRoomId, viewedSnapshot, props.user.id);
  const streamByKey = new Map(
    (inViewedVoiceRoom ? props.remoteStreams : []).map((item) => [remoteStreamKey(item.userId, item.kind), item.stream])
  );
  for (const preview of inViewedVoiceRoom ? props.localPreviews : []) {
    streamByKey.set(remoteStreamKey(props.user.id, preview.kind), preview.stream);
  }
  const mediaByUser = new Map(snapshotMembers.map((member) => [member.user.userId, member.media]));
  const moderationByUser = new Map(snapshotMembers.map((member) => [member.user.userId, member.moderation]));
  const mediaFor = (userId: string) =>
    userId === props.user.id && inViewedVoiceRoom
      ? {
          mic: props.controls.mic.on && (mediaByUser.get(userId)?.mic ?? true),
          camera: props.controls.camera.on,
          screen: props.controls.screenShare.on,
          deafened: props.controls.deafen.on,
          speaking: mediaByUser.get(userId)?.speaking ?? false
        }
      : mediaByUser.get(userId);
  const visualSources: StageSource[] = participants.flatMap((participant) => {
    const media = mediaFor(participant.userId);
    return (["camera", "screen"] as const)
      .filter((kind) => media?.[kind])
      .map((kind) => ({
        key: visualTargetKey({ publisherUserId: participant.userId, kind }),
        kind,
        ownerId: participant.userId,
        ownerName: participant.nickname,
        ownerIsLocal: participant.userId === props.user.id,
        connectionWarning:
          inViewedVoiceRoom &&
          kind === "screen" &&
          participant.userId !== props.user.id &&
          props.screenConnectionWarnings[participant.userId],
        height:
          kind !== "screen"
            ? undefined
            : participant.userId === props.user.id
              ? streamByKey.get(remoteStreamKey(participant.userId, kind))?.getVideoTracks()[0]?.getSettings().height
              : props.screenHeights[participant.userId],
        stream: streamByKey.get(remoteStreamKey(participant.userId, kind)) ?? null,
        target: participant.userId === props.user.id ? null : { publisherUserId: participant.userId, kind },
        onPlaybackReady:
          kind === "screen"
            ? (track: MediaStreamTrack) => props.onScreenPlaybackReady?.(participant.userId, track)
            : undefined,
        onRetry: kind === "screen" ? () => props.onRetryScreenPlayback?.(participant.userId) : undefined,
        connectionStatus:
          participant.userId === props.user.id
            ? "ready"
            : kind === "screen"
              ? (props.screenPlaybackStates?.[participant.userId] ?? "connecting")
              : connectionStatusFor(
                  props.peerConnectionStates[participant.userId] ?? "new",
                  Boolean(streamByKey.get(remoteStreamKey(participant.userId, kind)))
                )
      }));
  });
  const pendingLiveWatch = props.pendingLiveWatch?.roomId === viewedRoomId ? props.pendingLiveWatch : null;
  const requestedLiveSource = pendingLiveWatch
    ? (visualSources.find(
        (source) => source.ownerId === pendingLiveWatch.publisherUserId && source.kind === "screen"
      ) ?? null)
    : null;
  const requestedLiveSourceKey = requestedLiveSource?.key;
  const hasViewedSnapshot = Boolean(viewedSnapshot);
  const selectedRemoteKeys = new Set(
    inViewedVoiceRoom ? props.visualTargets.map(visualTargetKey).filter((key) => !suppressedKeys.has(key)) : []
  );
  const selectedKeys = new Set([...selectedRemoteKeys, ...(inViewedVoiceRoom ? localStageKeys : [])]);
  const stageSources = (inViewedVoiceRoom ? visualSources : []).filter(
    (source) => selectedKeys.has(source.key) && (source.kind !== "screen" || screenStageKeys.includes(source.key))
  );
  const focusedSource = stageSources.find((source) => source.key === focusedSourceKey) ?? null;
  const hasOtherStreams = visualSources.some((source) => source.kind === "screen" && source.key !== focusedSource?.key);
  const scene = useCallScene(Boolean(focusedSource));
  // Notifications are drawn on the page that fullscreen covers, so an error
  // raised since it opened is repeated inside it.
  const seenErrorRevision = useRef(props.voiceErrorRevision);
  if (!scene.fullscreen) seenErrorRevision.current = props.voiceErrorRevision;
  const coveredError =
    scene.fullscreen && props.voiceError && props.voiceErrorRevision !== seenErrorRevision.current
      ? props.t(props.voiceError as TranslationKey)
      : "";
  // Both, so an older stage message cannot hide a microphone that just failed.
  const sceneStatus = [coveredError, stageStatus].filter(Boolean).join(" ");
  const hasVoiceActivity = Boolean(props.activeVoiceRoomId || snapshotMembers.length > 0);
  const targetTextRoom = resolveRememberedRoom(props.rooms.text, props.roomHistory[props.activeServerId]?.text);

  const selectionGeneration = useRef(0);
  const latestSelection = useRef({ targets: props.visualTargets, clear: props.onSetVisualSubscriptions });
  latestSelection.current = { targets: props.visualTargets, clear: props.onSetVisualSubscriptions };
  useEffect(() => {
    selectionGeneration.current += 1;
    selectionPendingRef.current = false;
    setSelectionPending(false);
    setLocalStageKeys([]);
    setScreenStageKeys([]);
    setSuppressedKeys(new Set());
    setFocusedSourceKey(null);
    setStageStatus("");
    return () => {
      selectionGeneration.current += 1;
      if (latestSelection.current.targets.length) void latestSelection.current.clear([]).catch(() => undefined);
    };
  }, [viewedRoomId]);

  const availableSourceKeys = visualSources.map((source) => source.key).join("|");
  useEffect(() => {
    const available = new Set(availableSourceKeys ? availableSourceKeys.split("|") : []);
    setLocalStageKeys((keys) => keys.filter((key) => available.has(key)));
    setScreenStageKeys((keys) => keys.filter((key) => available.has(key)));
    setFocusedSourceKey((key) => (key && available.has(key) ? key : null));
    if (!inViewedVoiceRoom) return;
    const remaining = visualTargets.filter((target) => available.has(visualTargetKey(target)));
    if (remaining.length !== visualTargets.length) void onSetVisualSubscriptions(remaining).catch(() => undefined);
  }, [availableSourceKeys, inViewedVoiceRoom, visualTargets, onSetVisualSubscriptions]);

  // Enlarging swaps which button stands for a camera, and a pending selection
  // disables them all, so focus follows once both have settled.
  const focusAfterSelection = useRef<string | null>(null);
  const focusedKey = focusedSource?.key;
  useEffect(() => {
    if (selectionPending || !focusAfterSelection.current) return;
    tileButtons.current.get(focusAfterSelection.current)?.focus();
    focusAfterSelection.current = null;
  }, [focusedKey, selectionPending]);

  // The enlarged tile comes first, so a member who scrolled down to press Watch
  // would otherwise be left looking at the tiles beneath it.
  useEffect(() => {
    if (focusedKey) tileButtons.current.get(focusedKey)?.closest("li")?.scrollIntoView({ block: "start" });
  }, [focusedKey]);

  const updateRemoteSelection = async (targets: VisualTarget[], focusKey: string | null) => {
    const generation = selectionGeneration.current;
    const response = await props.onSetVisualSubscriptions(targets);
    if (generation !== selectionGeneration.current) return false;
    if (
      response.ok &&
      (!focusKey ||
        !targets.some((target) => visualTargetKey(target) === focusKey) ||
        response.targets.some((target) => visualTargetKey(target) === focusKey))
    ) {
      setFocusedSourceKey(focusKey);
      setStageStatus("");
      return true;
    }
    props.onRequestVoiceSnapshot(viewedRoomId ?? props.activeVoiceRoomId ?? "");
    setStageStatus(props.t("voice.sourceUnavailable"));
    return false;
  };

  const watchSource = (source: StageSource) => {
    if (!source.ownerIsLocal && source.kind === "screen" && viewedRoomId && props.activeVoiceRoomId !== viewedRoomId) {
      props.onWatchLive({
        serverId: props.activeServerId,
        roomId: viewedRoomId,
        publisherUserId: source.ownerId,
        nickname: source.ownerName
      });
      return;
    }
    // Already watched, in the grid: enlarging it asks the server for nothing.
    if (selectedKeys.has(source.key) && (source.kind === "screen" || focusedSource?.key !== source.key)) {
      if (source.kind === "screen") setScreenStageKeys([source.key]);
      setFocusedSourceKey(source.key);
      focusAfterSelection.current = source.key;
      return;
    }
    if (selectionPendingRef.current) return;
    const selection =
      source.kind === "screen"
        ? {
            targets: source.target
              ? [
                  ...props.visualTargets.filter(
                    (target) =>
                      !suppressedRef.current.has(visualTargetKey(target)) && visualTargetKey(target) !== source.key
                  ),
                  source.target
                ]
              : props.visualTargets,
            localKeys: source.target ? localStageKeys : [source.key],
            focusKey: source.key
          }
        : stageTileSelection(
            selectedKeys,
            source,
            props.visualTargets.filter(
              (target) => target.kind === "screen" && !suppressedRef.current.has(visualTargetKey(target))
            )
          );
    const generation = selectionGeneration.current;
    selectionPendingRef.current = true;
    setSelectionPending(true);
    void updateRemoteSelection(selection.targets, selection.focusKey)
      .then((ok) => {
        if (!ok || generation !== selectionGeneration.current) return;
        setLocalStageKeys(selection.localKeys);
        if (source.kind === "screen") {
          setSuppressedKeys((keys) => {
            const next = new Set(keys);
            next.delete(source.key);
            return next;
          });
          setScreenStageKeys([source.key]);
        } else setScreenStageKeys([]);
        focusAfterSelection.current = source.key;
      })
      .catch(() => {
        if (generation === selectionGeneration.current) setStageStatus(props.t("voice.sourceUnavailable"));
      })
      .finally(() => {
        if (generation === selectionGeneration.current) {
          selectionPendingRef.current = false;
          setSelectionPending(false);
        }
      });
  };

  const dismissStage = (source: StageSource) => {
    if (source.kind !== "screen") {
      watchSource(source);
      return;
    }
    setScreenStageKeys((keys) => keys.filter((key) => key !== source.key));
    setFocusedSourceKey(null);
    window.setTimeout(() => tileButtons.current.get(source.key)?.focus(), 0);
  };
  const activateSource = (source: StageSource) => {
    const enlarged = source.key === focusedSource?.key;
    if (!enlarged) watchSource(source);
    else if (stageClickAction(scene.fullscreen, true) === "exit-fullscreen") scene.toggleFullscreen?.();
    else dismissStage(source);
  };
  const unwatchSource = (source: StageSource) => {
    selectionGeneration.current += 1;
    selectionPendingRef.current = false;
    setSelectionPending(false);
    const nextSuppressed = new Set(suppressedRef.current);
    nextSuppressed.add(source.key);
    suppressedRef.current = nextSuppressed;
    setSuppressedKeys(nextSuppressed);
    setScreenStageKeys((keys) => keys.filter((key) => key !== source.key));
    // Another stream may be the enlarged one; stopping this one leaves it there.
    setFocusedSourceKey((key) => (key === source.key ? null : key));
    if (pendingLiveWatch?.publisherUserId === source.ownerId) props.onLiveWatchHandled();
    const generation = selectionGeneration.current;
    void props
      .onSetVisualSubscriptions(props.visualTargets.filter((target) => !nextSuppressed.has(visualTargetKey(target))))
      .then((response) => {
        if (!response.ok && generation === selectionGeneration.current) setStageStatus(props.t("voice.unwatchFailed"));
      })
      .catch(() => {
        if (generation === selectionGeneration.current) setStageStatus(props.t("voice.unwatchFailed"));
      });
    window.setTimeout(() => tileButtons.current.get(source.key)?.focus(), 0);
  };

  // A LIVE request runs when its source or room becomes ready. Rendering a new
  // source object or changing a presentation callback must not repeat it.
  const joinRequestedLive = useEffectEvent(() => {
    if (!pendingLiveWatch) {
      liveWatchAttemptRef.current = null;
      return;
    }
    if (
      props.socketState !== "live" ||
      !viewedRoomId ||
      props.activeVoiceRoomId === viewedRoomId ||
      !requestedLiveSource
    )
      return;
    if (liveWatchAttemptRef.current === pendingLiveWatch) return;
    liveWatchAttemptRef.current = pendingLiveWatch;
    setStageStatus("");
    const generation = selectionGeneration.current;
    void props
      .onJoinVoice(viewedRoomId, {
        microphoneEnabled: true,
        visualTargets: [{ publisherUserId: pendingLiveWatch.publisherUserId, kind: "screen" }]
      })
      .then((ok) => {
        if (!ok && generation === selectionGeneration.current && latestWatch.current === pendingLiveWatch) {
          setStageStatus(props.t("voice.sourceUnavailable"));
          props.onLiveWatchHandled();
        }
      })
      .catch(() => {
        if (generation !== selectionGeneration.current || latestWatch.current !== pendingLiveWatch) return;
        setStageStatus(props.t("voice.sourceUnavailable"));
        props.onLiveWatchHandled();
      });
  });
  useEffect(() => {
    joinRequestedLive();
  }, [pendingLiveWatch, props.activeVoiceRoomId, props.socketState, requestedLiveSourceKey, viewedRoomId]);

  const selectRequestedLive = useEffectEvent(() => {
    if (!pendingLiveWatch || props.socketState !== "live" || !inViewedVoiceRoom || !requestedLiveSource) return;
    if (requestedLiveSource.ownerIsLocal) {
      setLocalStageKeys([requestedLiveSource.key]);
      setScreenStageKeys([requestedLiveSource.key]);
      setFocusedSourceKey(requestedLiveSource.key);
      props.onLiveWatchHandled();
      return;
    }
    if (!requestedLiveSource.target) return;
    const generation = selectionGeneration.current;
    void updateRemoteSelection([requestedLiveSource.target], requestedLiveSource.key)
      .then((ok) => {
        if (ok && generation === selectionGeneration.current) {
          setLocalStageKeys([]);
          setScreenStageKeys([requestedLiveSource.key]);
          setSuppressedKeys((keys) => {
            const next = new Set(keys);
            next.delete(requestedLiveSource.key);
            return next;
          });
        }
      })
      .catch(() => {
        if (generation === selectionGeneration.current) setStageStatus(props.t("voice.sourceUnavailable"));
      })
      .finally(() => {
        if (generation === selectionGeneration.current && latestWatch.current === pendingLiveWatch)
          props.onLiveWatchHandled();
      });
  });
  useEffect(() => {
    selectRequestedLive();
  }, [pendingLiveWatch, inViewedVoiceRoom, props.socketState, requestedLiveSourceKey, viewedRoomId]);

  const rejectUnavailableLive = useEffectEvent(() => {
    if (pendingLiveWatch && viewedSnapshot && props.socketState === "live" && !requestedLiveSource) {
      setStageStatus(props.t("voice.sourceUnavailable"));
      props.onLiveWatchHandled();
    }
  });
  useEffect(() => {
    rejectUnavailableLive();
  }, [pendingLiveWatch, hasViewedSnapshot, requestedLiveSourceKey, props.socketState]);

  // On the enlarged picture, or under the tiles when nothing is enlarged. A
  // narrow screen hides it outside fullscreen: its bottom bar has these buttons.
  const callBar = inViewedVoiceRoom ? (
    <div ref={scene.callBarRef} className="call-bar-controls" role="group" aria-label={props.t("voice.callControls")}>
      <CallControls {...props} />
    </div>
  ) : null;
  const renderStream = (source: StageSource) => {
    const selected = selectedKeys.has(source.key);
    const enlarged = source.key === focusedSource?.key;
    const isRemoteScreen = source.kind === "screen" && !source.ownerIsLocal;
    return (
      <li className={`voice-stream-tile ${enlarged ? "is-enlarged" : ""}`} key={source.key}>
        <StreamTile
          source={source}
          selected={selected || source.ownerIsLocal}
          watched={
            inViewedVoiceRoom &&
            isRemoteScreen &&
            (selected || props.visualTargets.some((target) => visualTargetKey(target) === source.key))
          }
          enlarged={enlarged}
          fullscreen={enlarged && scene.fullscreen}
          peopleHidden={peopleHidden}
          disabled={
            // Shrinking a screen, or leaving fullscreen, asks the server for nothing.
            enlarged
              ? source.kind === "camera" && !scene.fullscreen && props.socketState !== "live"
              : props.socketState !== "live" || selectionPending || (source.ownerIsLocal && !inViewedVoiceRoom)
          }
          retryDisabled={props.socketState !== "live"}
          media={mediaFor(source.ownerId)}
          moderation={moderationByUser.get(source.ownerId)}
          volume={
            isRemoteScreen && selected && source.stream?.getAudioTracks().length
              ? (props.screenVolumes[source.stream.id] ?? DEFAULT_VOLUME_PERCENT)
              : undefined
          }
          callBar={enlarged ? callBar : undefined}
          buttonRef={(button) => {
            if (button) tileButtons.current.set(source.key, button);
            else tileButtons.current.delete(source.key);
          }}
          onActivate={() => activateSource(source)}
          onRetry={source.onRetry}
          onUnwatch={() => unwatchSource(source)}
          onVolume={(value) => {
            if (source.stream) props.onScreenVolumeChange(source.stream.id, value);
          }}
          onToggleFullscreen={scene.toggleFullscreen}
          onTogglePeople={() => setPeopleHidden((hidden) => !hidden)}
          t={props.t}
        />
      </li>
    );
  };

  return (
    <main className="main-panel" id="main-content">
      <RoomHeader
        title={props.currentRoom?.name ?? props.t("room.lobbyVoice")}
        subtitle={props.t("common.connected", { count: connectedCount })}
        kind="voice"
        actionLabel={targetTextRoom ? props.t("room.openChannel", { channel: targetTextRoom.name }) : undefined}
        onAction={
          targetTextRoom
            ? () => props.onNavigate(serverPath(props.activeServerId, "text", targetTextRoom.id))
            : undefined
        }
      />
      {hasVoiceActivity ? (
        <section className="call-surface voice-control-room" aria-label={props.t("room.voiceRooms")}>
          {visualSources
            .filter(
              (source) =>
                source.kind === "screen" && !source.ownerIsLocal && selectedKeys.has(source.key) && source.stream
            )
            .map((source) => (
              <RemoteAudio
                key={source.key}
                stream={source.stream!}
                muted={false}
                volume={combineOutputVolume(
                  props.screenVolumes[source.stream!.id] ?? DEFAULT_VOLUME_PERCENT,
                  props.audioLevels.output
                )}
              />
            ))}
          <section
            ref={scene.sceneRef}
            className={`call-scene ${focusedSource ? "is-enlarged" : ""} ${scene.idle ? "is-idle" : ""} ${focusedSource && peopleHidden ? "is-people-hidden" : ""} ${hasOtherStreams ? "has-other-streams" : ""} ${scene.fullscreen ? "is-fullscreen" : ""}`}
            aria-label={focusedSource ? props.t("voice.stage") : undefined}
            onPointerMove={focusedSource ? scene.wake : undefined}
            onPointerDown={focusedSource ? scene.wake : undefined}
            onKeyDown={focusedSource ? scene.wake : undefined}
          >
            <ul className="voice-tile-grid" aria-label={props.t("common.members")}>
              {/* One flat array: a stream keeps its element, and its picture, only within one. */}
              {[
                ...(focusedSource ? [renderStream(focusedSource)] : []),
                ...participants.map((participant) => {
                  const media = mediaFor(participant.userId);
                  const moderation = moderationByUser.get(participant.userId);
                  const isSpeaking = Boolean(
                    inViewedVoiceRoom && media?.speaking && media.mic && !media.deafened && !moderation?.muted
                  );
                  // An enlarged camera is its own tile; the person stays, for their menu.
                  const camera = visualSources.find(
                    (source) =>
                      source.ownerId === participant.userId &&
                      source.kind === "camera" &&
                      source.key !== focusedSource?.key
                  );
                  return (
                    <li
                      className={`voice-person-tile ${isSpeaking ? "is-speaking" : ""} ${camera && selectedKeys.has(camera.key) ? "is-selected" : ""}`}
                      key={participant.userId}
                    >
                      <StageMemberActions member={participant} roomId={viewedRoomId ?? ""} moderation={moderation}>
                        {camera && inViewedVoiceRoom ? (
                          <button
                            className="voice-person-watch"
                            ref={(button) => {
                              if (button) tileButtons.current.set(camera.key, button);
                              else tileButtons.current.delete(camera.key);
                            }}
                            type="button"
                            disabled={props.socketState !== "live" || selectionPending}
                            aria-pressed={selectedKeys.has(camera.key)}
                            aria-label={props.t("voice.addToStage", { nickname: participant.nickname })}
                            onClick={() => watchSource(camera)}
                          >
                            {camera.stream ? (
                              <RemoteVideo stream={camera.stream} muted />
                            ) : (
                              <span className="call-avatar" aria-hidden="true">
                                {initial(participant.nickname)}
                              </span>
                            )}
                            <span className="voice-tile-caption">
                              <strong>{participant.nickname}</strong>
                              <VoiceStatusBadges media={media} moderation={moderation} t={props.t} showVisual={false} />
                            </span>
                          </button>
                        ) : (
                          <>
                            <span className="call-avatar" aria-hidden="true">
                              {initial(participant.nickname)}
                            </span>
                            <span className="voice-tile-caption">
                              <strong>{participant.nickname}</strong>
                              <VoiceStatusBadges media={media} moderation={moderation} t={props.t} showVisual={false} />
                            </span>
                          </>
                        )}
                      </StageMemberActions>
                    </li>
                  );
                }),
                ...visualSources
                  .filter((source) => source.kind === "screen" && source.key !== focusedSource?.key)
                  .map(renderStream)
              ]}
            </ul>
            {callBar && !focusedSource ? <div className="call-bar">{callBar}</div> : null}
            {sceneStatus ? (
              <p className="voice-stage-status" aria-live="polite">
                {sceneStatus}
              </p>
            ) : null}
          </section>

          {inViewedVoiceRoom ? (
            <MusicPanel
              members={snapshotMembers}
              queues={props.musicQueues}
              roomId={viewedRoomId ?? null}
              connected={props.socketState === "live"}
              onMusicControl={props.onMusicControl}
              t={props.t}
            />
          ) : null}
        </section>
      ) : (
        <section className="call-surface">
          <EmptyState title={props.t("room.noActiveVoice")} copy={props.t("room.noActiveVoiceCopy")} kind="voice" />
        </section>
      )}
    </main>
  );
}
