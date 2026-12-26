import { useId, type ReactNode } from "react";

/**
 * A filled glyph on the 24-unit grid. `cut` is taken out of the shape, so what
 * is behind the icon shows through and one drawing works on any surface. `off`
 * strikes it through, with a gap either side: a bare line over a filled shape of
 * the same colour would vanish into it.
 */
export function SolidIcon({ children, cut, off = false }: { children: ReactNode; cut?: ReactNode; off?: boolean }) {
  const mask = useId();
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      {cut || off ? (
        <mask id={mask} maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24">
          <rect width="24" height="24" fill="#fff" stroke="none" />
          <g stroke="#000" strokeWidth="2">
            {cut}
            {off ? <path d="m3 3 18 18" strokeWidth="5.4" /> : null}
          </g>
        </mask>
      ) : null}
      <g fill="currentColor" stroke="none" mask={cut || off ? `url(#${mask})` : undefined}>
        {children}
      </g>
      {off ? <path d="m3 3 18 18" /> : null}
    </svg>
  );
}
/** A line inside a filled glyph, such as a microphone's stand. */
function Line({ d, width = 2.4 }: { d: string; width?: number }) {
  return <path d={d} fill="none" stroke="currentColor" strokeWidth={width} />;
}
export function ArrowIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M5 12h14" />
      <path d="m13 6 6 6-6 6" />
    </svg>
  );
}
export function ChevronIcon({ direction }: { direction: "down" | "right" }) {
  return (
    <svg className="ui-icon channel-category-chevron" viewBox="0 0 24 24" aria-hidden="true">
      <path d={direction === "down" ? "m6 9 6 6 6-6" : "m9 6 6 6-6 6"} />
    </svg>
  );
}
export function ChatIcon() {
  return (
    <SolidIcon>
      <path d="M5.5 3h13a3 3 0 0 1 3 3v9a3 3 0 0 1-3 3H11l-4.3 3.6c-.7.6-1.7.1-1.7-.8V18a3 3 0 0 1-2.5-3V6a3 3 0 0 1 3-3Z" />
    </SolidIcon>
  );
}
export function EmojiIcon() {
  return (
    <SolidIcon
      cut={
        <>
          <path d="M7.5 14a5.2 5.2 0 0 0 9 0" fill="none" />
          <path d="M8.6 9.3h.01M15.4 9.3h.01" strokeWidth="2.8" />
        </>
      }
    >
      <circle cx="12" cy="12" r="10" />
    </SolidIcon>
  );
}
export function MenuIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M5 7h14" />
      <path d="M5 12h14" />
      <path d="M5 17h14" />
    </svg>
  );
}
export function UsersIcon() {
  return (
    <SolidIcon>
      <circle cx="12" cy="7" r="4.75" />
      <path d="M3 20.2c0-4.2 4-6.7 9-6.7s9 2.5 9 6.7c0 1-.8 1.8-1.8 1.8H4.8c-1 0-1.8-.8-1.8-1.8Z" />
    </SolidIcon>
  );
}
export function CrownIcon() {
  return (
    <SolidIcon>
      <path d="M2.7 7.2c-.1-1 1-1.6 1.8-1l3.8 3.2L11 4.2c.4-.8 1.6-.8 2 0l2.7 5.2 3.8-3.2c.8-.6 1.9 0 1.8 1L20 16.1c-.1.8-.8 1.4-1.6 1.4H5.6c-.8 0-1.5-.6-1.6-1.4Z" />
      <Line d="M5.5 20.8h13" />
    </SolidIcon>
  );
}
export function ShieldIcon() {
  return (
    <SolidIcon cut={<path d="M8.5 12h7" />}>
      <path d="M11.3 2.2c.4-.2.9-.2 1.4 0l6.8 2.5c.7.3 1.2 1 1.2 1.8V12c0 4.9-3.5 8.3-8.1 9.9-.4.1-.8.1-1.2 0C6.8 20.3 3.3 16.9 3.3 12V6.5c0-.8.5-1.5 1.2-1.8Z" />
    </SolidIcon>
  );
}
export function UserPlusIcon() {
  return (
    <SolidIcon>
      <circle cx="9" cy="7.5" r="4.25" />
      <path d="M1.5 19.8c0-3.7 3.3-6 7.5-6s7.5 2.3 7.5 6c0 .9-.7 1.6-1.6 1.6H3.1c-.9 0-1.6-.7-1.6-1.6Z" />
      <Line d="M19 7v6M16 10h6" />
    </SolidIcon>
  );
}
export function LinkIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M10 14a4 4 0 0 0 6 .5l2-2a4 4 0 0 0-5.7-5.7l-1 1" />
      <path d="M14 10a4 4 0 0 0-6-.5l-2 2A4 4 0 0 0 11.7 17l1-1" />
    </svg>
  );
}
export function PlusIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M12 5v14" />
      <path d="M5 12h14" />
    </svg>
  );
}
export function CopyIcon() {
  return (
    <SolidIcon>
      <rect x="8" y="8" width="14" height="14" rx="3" />
      <Line d="M4.8 15.6a2 2 0 0 1-1.6-2V5.6a2.4 2.4 0 0 1 2.4-2.4h8a2 2 0 0 1 2 1.6" width={2.2} />
    </SolidIcon>
  );
}
export function GearIcon() {
  return (
    <SolidIcon cut={<circle cx="12" cy="12" r="3.4" fill="#000" stroke="none" />}>
      <path d="M19.4 15a1.6 1.6 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.6 1.6 0 0 0-1.8-.3 1.6 1.6 0 0 0-1 1.5v.2a2 2 0 1 1-4 0v-.1a1.6 1.6 0 0 0-1-1.5 1.6 1.6 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.6 1.6 0 0 0 .3-1.8 1.6 1.6 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.6 1.6 0 0 0 1.5-1 1.6 1.6 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.6 1.6 0 0 0 1.8.3H9a1.6 1.6 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.6 1.6 0 0 0 1 1.5 1.6 1.6 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.6 1.6 0 0 0-.3 1.8V9a1.6 1.6 0 0 0 1.5 1h.2a2 2 0 1 1 0 4H21a1.6 1.6 0 0 0-1.5 1Z" />
    </SolidIcon>
  );
}
export function RefreshIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M20 12a8 8 0 1 1-2.3-5.6" />
      <path d="M20 4v5h-5" />
    </svg>
  );
}
export function CloseIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d="m6 6 12 12" />
      <path d="m18 6-12 12" />
    </svg>
  );
}
export function EditIcon() {
  return (
    <SolidIcon>
      <path d="M14.3 4.9 19.1 9.7 8.9 19.9c-.3.3-.6.5-1 .6l-4 1c-.8.2-1.6-.5-1.4-1.4l1-4c.1-.4.3-.7.6-1Z" />
      <path d="m15.7 3.5.9-.9a2.6 2.6 0 0 1 3.7 0l1.1 1.1a2.6 2.6 0 0 1 0 3.7l-.9.9Z" />
    </SolidIcon>
  );
}
export function ListIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M9 6h11M9 12h11M9 18h11M4 6h.01M4 12h.01M4 18h.01" />
    </svg>
  );
}
export function TrashIcon() {
  return (
    <SolidIcon cut={<path d="M10 12v6M14 12v6" strokeWidth="1.8" />}>
      <path d="M4.9 8.5h14.2l-.8 10.8a2.9 2.9 0 0 1-2.9 2.7H8.6a2.9 2.9 0 0 1-2.9-2.7Z" />
      <Line d="M4 5.6h16M9.5 3.2h5" />
    </SolidIcon>
  );
}
export function LeaveIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <g fill="currentColor" strokeWidth="0.5">
        <path d="M12.9999 2C10.2385 2 7.99991 4.23858 7.99991 7C7.99991 7.55228 8.44762 8 8.99991 8C9.55219 8 9.99991 7.55228 9.99991 7C9.99991 5.34315 11.3431 4 12.9999 4H16.9999C18.6568 4 19.9999 5.34315 19.9999 7V17C19.9999 18.6569 18.6568 20 16.9999 20H12.9999C11.3431 20 9.99991 18.6569 9.99991 17C9.99991 16.4477 9.55219 16 8.99991 16C8.44762 16 7.99991 16.4477 7.99991 17C7.99991 19.7614 10.2385 22 12.9999 22H16.9999C19.7613 22 21.9999 19.7614 21.9999 17V7C21.9999 4.23858 19.7613 2 16.9999 2H12.9999Z" />
        <path d="M13.9999 11C14.5522 11 14.9999 11.4477 14.9999 12C14.9999 12.5523 14.5522 13 13.9999 13V11Z" />
        <path d="M5.71783 11C5.80685 10.8902 5.89214 10.7837 5.97282 10.682C6.21831 10.3723 6.42615 10.1004 6.57291 9.90549C6.64636 9.80795 6.70468 9.72946 6.74495 9.67492L6.79152 9.61162L6.804 9.59454L6.80842 9.58848C6.80846 9.58842 6.80892 9.58778 5.99991 9L6.80842 9.58848C7.13304 9.14167 7.0345 8.51561 6.58769 8.19098C6.14091 7.86637 5.51558 7.9654 5.19094 8.41215L5.18812 8.41602L5.17788 8.43002L5.13612 8.48679C5.09918 8.53682 5.04456 8.61033 4.97516 8.7025C4.83623 8.88702 4.63874 9.14542 4.40567 9.43937C3.93443 10.0337 3.33759 10.7481 2.7928 11.2929L2.08569 12L2.7928 12.7071C3.33759 13.2519 3.93443 13.9663 4.40567 14.5606C4.63874 14.8546 4.83623 15.113 4.97516 15.2975C5.04456 15.3897 5.09918 15.4632 5.13612 15.5132L5.17788 15.57L5.18812 15.584L5.19045 15.5872C5.51509 16.0339 6.14091 16.1336 6.58769 15.809C7.0345 15.4844 7.13355 14.859 6.80892 14.4122L5.99991 15C6.80892 14.4122 6.80897 14.4123 6.80892 14.4122L6.804 14.4055L6.79152 14.3884L6.74495 14.3251C6.70468 14.2705 6.64636 14.1921 6.57291 14.0945C6.42615 13.8996 6.21831 13.6277 5.97282 13.318C5.89214 13.2163 5.80685 13.1098 5.71783 13H13.9999V11H5.71783Z" />
      </g>
    </svg>
  );
}
export function HangUpIcon() {
  return (
    <svg className="ui-icon" viewBox="0 -20 256 256" aria-hidden="true">
      <path
        fill="currentColor"
        stroke="none"
        d="M231.59,90.13h0C175.44,34,80.56,34,24.41,90.13c-20,20-21.92,49.49-4.69,71.71A16,16,0,0,0,32.35,168a15.8,15.8,0,0,0,5.75-1.08l49-17.37.29-.11a16,16,0,0,0,9.75-11.73l5.9-29.52a76.52,76.52,0,0,1,49.68-.11h0l6.21,29.75a16,16,0,0,0,9.72,11.59l.29.11,49,17.39a16,16,0,0,0,18.38-5.06C253.51,139.62,251.58,110.13,231.59,90.13Z"
      />
    </svg>
  );
}
export function MaximizeIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M8 3H3v5" />
      <path d="M16 3h5v5" />
      <path d="M21 16v5h-5" />
      <path d="M3 16v5h5" />
    </svg>
  );
}
export function MinimizeIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M3 8h5V3" />
      <path d="M21 8h-5V3" />
      <path d="M16 21v-5h5" />
      <path d="M8 21v-5H3" />
    </svg>
  );
}
export function EyeIcon({ off = false }: { off?: boolean }) {
  return (
    <SolidIcon off={off} cut={<circle cx="12" cy="12" r="3.6" fill="none" />}>
      <path d="M12 4c5.1 0 8.8 3.7 10.4 6.8.4.8.4 1.6 0 2.4C20.8 16.3 17.1 20 12 20S3.2 16.3 1.6 13.2c-.4-.8-.4-1.6 0-2.4C3.2 7.7 6.9 4 12 4Z" />
    </SolidIcon>
  );
}
export function MoreIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <circle cx="5" cy="12" r="2" fill="currentColor" stroke="none" />
      <circle cx="12" cy="12" r="2" fill="currentColor" stroke="none" />
      <circle cx="19" cy="12" r="2" fill="currentColor" stroke="none" />
    </svg>
  );
}
export function GripIcon() {
  return (
    <svg className="ui-icon grip-icon" viewBox="0 0 16 20" aria-hidden="true">
      <circle cx="5" cy="4" r="1.8" fill="currentColor" stroke="none" />
      <circle cx="11" cy="4" r="1.8" fill="currentColor" stroke="none" />
      <circle cx="5" cy="10" r="1.8" fill="currentColor" stroke="none" />
      <circle cx="11" cy="10" r="1.8" fill="currentColor" stroke="none" />
      <circle cx="5" cy="16" r="1.8" fill="currentColor" stroke="none" />
      <circle cx="11" cy="16" r="1.8" fill="currentColor" stroke="none" />
    </svg>
  );
}
export function VolumeIcon() {
  return (
    <SolidIcon>
      <path d="M3.5 8.8h3.2l4.7-4.3c.7-.6 1.8-.1 1.8.8v13.4c0 .9-1.1 1.4-1.8.8l-4.7-4.3H3.5A1.7 1.7 0 0 1 1.8 13.5v-3A1.7 1.7 0 0 1 3.5 8.8Z" />
      <Line d="M16.4 9a4.3 4.3 0 0 1 0 6M19.3 5.9a8.6 8.6 0 0 1 0 12.2" />
    </SolidIcon>
  );
}
export function MicIcon({ off }: { off: boolean }) {
  return (
    <SolidIcon off={off}>
      <rect x="7.75" y="1.5" width="8.5" height="13.5" rx="4.25" />
      <Line d="M4.8 11a7.2 7.2 0 0 0 14.4 0M12 18.5v3" />
    </SolidIcon>
  );
}
export function HeadsetIcon({ off }: { off: boolean }) {
  return (
    <SolidIcon off={off}>
      <rect x="2" y="12.5" width="6.5" height="9" rx="2.5" />
      <rect x="15.5" y="12.5" width="6.5" height="9" rx="2.5" />
      <Line d="M3.4 15v-3.4a8.6 8.6 0 0 1 17.2 0V15" width={2.6} />
    </SolidIcon>
  );
}
export function CameraIcon({ off }: { off: boolean }) {
  return (
    <SolidIcon off={off}>
      <rect x="1.5" y="5" width="14.5" height="14" rx="3.2" />
      <path d="m17.5 10.4 3.5-2.5a1 1 0 0 1 1.6.8v6.6a1 1 0 0 1-1.6.8l-3.5-2.5Z" />
    </SolidIcon>
  );
}
export function ScreenIcon({ off }: { off: boolean }) {
  return (
    <SolidIcon off={off} cut={off ? null : <path d="M12 14.3V7M8.7 10 12 6.7 15.3 10" fill="none" />}>
      <rect x="1.5" y="3" width="21" height="15" rx="3.2" />
      <Line d="M8 21.3h8" />
    </SolidIcon>
  );
}
/** The Voxly app on this computer. No arrow: that one means sharing a screen. */
export function DesktopAppIcon() {
  return (
    <SolidIcon>
      <rect x="1.5" y="3" width="21" height="15" rx="3.2" />
      <Line d="M8 21.3h8" />
    </SolidIcon>
  );
}
export function ReplyIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M9 8 5 12l4 4" />
      <path d="M5 12h8a6 6 0 0 1 6 6v1" />
    </svg>
  );
}
export function PlayIcon() {
  return (
    <SolidIcon>
      <path d="M6.5 4.7c0-1.3 1.4-2 2.5-1.4l11.2 7.2c1 .7 1 2.2 0 2.9L9 20.7c-1.1.7-2.5 0-2.5-1.4Z" />
    </SolidIcon>
  );
}
export function PauseIcon() {
  return (
    <SolidIcon>
      <rect x="5" y="3.5" width="5.5" height="17" rx="1.8" />
      <rect x="13.5" y="3.5" width="5.5" height="17" rx="1.8" />
    </SolidIcon>
  );
}
export function SkipIcon() {
  return (
    <SolidIcon>
      <path d="M4 5.3c0-1.2 1.4-1.9 2.4-1.2l9 6.5c.9.7.9 2 0 2.7l-9 6.5c-1 .7-2.4 0-2.4-1.2Z" />
      <Line d="M19 4.8v14.4" width={2.8} />
    </SolidIcon>
  );
}
/** The Queue's head while it is sounding. Bars of unequal height so it reads as
 *  level rather than as a third play control. */
export function PlayingIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M6 13v6" />
      <path d="M12 6v13" />
      <path d="M18 10v9" />
    </svg>
  );
}

export function KeyboardIcon() {
  return (
    <SolidIcon
      cut={
        <path d="M5.5 8.5h.01M9.8 8.5h.01M14.2 8.5h.01M18.5 8.5h.01M5.5 12h.01M9.8 12h.01M14.2 12h.01M18.5 12h.01M8 15.7h8" />
      }
    >
      <rect x="1" y="4" width="22" height="16" rx="3.2" />
    </SolidIcon>
  );
}
export function BellIcon({ off = false }: { off?: boolean }) {
  return (
    <SolidIcon off={off}>
      <path d="M12 1.5A7.2 7.2 0 0 0 4.8 8.7v4.2l-1.7 2.7c-.7 1.1.1 2.4 1.3 2.4h15.2c1.2 0 2-1.3 1.3-2.4l-1.7-2.7V8.7A7.2 7.2 0 0 0 12 1.5Z" />
      <path d="M8.9 19.8a3.2 3.2 0 0 0 6.2 0Z" />
    </SolidIcon>
  );
}
/** The bell struck through: notifications for something are muted. */
export function BellOffIcon() {
  return <BellIcon off />;
}
export function HomeIcon() {
  return (
    <SolidIcon>
      <path d="M10.5 2.4a2.3 2.3 0 0 1 3 0l7.6 6.4c.6.5.9 1.2.9 1.9v8.5a2.8 2.8 0 0 1-2.8 2.8H15v-6a1.5 1.5 0 0 0-1.5-1.5h-3A1.5 1.5 0 0 0 9 16v6H4.8A2.8 2.8 0 0 1 2 19.2v-8.5c0-.7.3-1.4.9-1.9Z" />
    </SolidIcon>
  );
}
export function ExternalLinkIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M14 3h7v7M21 3l-11 11M10 5H5v14h14v-5" />
    </svg>
  );
}
export function DownloadIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M12 3v12m-5-5 5 5 5-5M4 16v5h16v-5" />
    </svg>
  );
}

export function PushPinIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 256 256" aria-hidden="true">
      <path
        fill="currentColor"
        stroke="none"
        d="M235.32,81.37,174.63,20.69a16,16,0,0,0-22.63,0L98.37,74.49c-10.66-3.34-35-7.37-60.4,13.14a16,16,0,0,0-1.29,23.78L85,159.71,42.34,202.34a8,8,0,0,0,11.32,11.32L96.29,171l48.29,48.29A16,16,0,0,0,155.9,224c.38,0,.75,0,1.13,0a15.93,15.93,0,0,0,11.64-6.33c19.64-26.1,17.75-47.32,13.19-60L235.33,104A16,16,0,0,0,235.32,81.37Z"
      />
    </svg>
  );
}
export function InfoCircleIcon() {
  return (
    <SolidIcon cut={<path d="M12 11.5v5M12 7.3h.01" strokeWidth="2.6" />}>
      <circle cx="12" cy="12" r="10" />
    </SolidIcon>
  );
}
export function ProfileIcon() {
  return (
    <SolidIcon
      cut={
        <>
          <circle cx="8.5" cy="9.8" r="2.3" fill="#000" stroke="none" />
          <path d="M4.8 16.3c.3-2 1.8-3.2 3.7-3.2s3.4 1.2 3.7 3.2Z" fill="#000" stroke="none" />
          <path d="M15.3 10h3.2M15.3 14h3.2" />
        </>
      }
    >
      <rect x="1.5" y="4" width="21" height="16" rx="3.2" />
    </SolidIcon>
  );
}
// Slanted like a typed hash, so a text channel reads as one at a glance.
export function HashIcon() {
  return (
    <svg className="ui-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M10 4 8 20M16 4l-2 16M5 9h15M4 15h15" />
    </svg>
  );
}
// A voice channel is somewhere you hear people, not only speak.
export const SpeakerIcon = VolumeIcon;
// A small padlock beside a Private channel's name (ADR-0037).
export function LockIcon() {
  return (
    <SolidIcon>
      <rect x="3.5" y="10" width="17" height="12" rx="3.2" />
      <Line d="M7.5 11V7.3a4.5 4.5 0 0 1 9 0V11" width={2.6} />
    </SolidIcon>
  );
}
