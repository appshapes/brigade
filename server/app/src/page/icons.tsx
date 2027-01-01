// The icons: one grid of 16, one stroke of 1.5, round ends. Each stands beside its word, or its button has a name.

import type { ReactNode } from "react";

const DRAWN = {
  add: <path d="M8 3.25v9.5M3.25 8h9.5" />,
  asks: <path d="M5.25 5.9a2.75 2.75 0 1 1 4.1 2.4C8.4 8.85 8 9.35 8 10.25M8 13h.01" />,
  back: <path d="M9.75 3.75 5.5 8l4.25 4.25" />,
  board: <><rect x="2.5" y="2.75" width="4.25" height="10.5" rx="1.25" /><rect x="9.25" y="2.75" width="4.25" height="6.75" rx="1.25" /></>,
  check: <path d="m3.25 8.4 3.1 3.1 6.4-7" />,
  ruled: <path d="M2.75 3.25h10.5v7.5H8l-3 2.5v-2.5H2.75zM5.5 7l1.75 1.75L10.5 5.5" />,
  close: <path d="m4 4 8 8M12 4l-8 8" />,
  comment: <path d="M4.25 2.75h7.5a2 2 0 0 1 2 2v4.5a2 2 0 0 1-2 2H7.5l-3.25 2.5v-2.5a2 2 0 0 1-2-2v-4.5a2 2 0 0 1 2-2Z" />,
  display: <><path d="M2.25 5h5.5M11.75 5h2M2.25 11h2M8.25 11h5.5" /><circle cx="9.75" cy="5" r="1.75" /><circle cx="6.25" cy="11" r="1.75" /></>,
  down: <path d="M8 3.25v9.5m4-4-4 4-4-4" />,
  edit: <path d="M10.4 3.2 12.8 5.6 5.6 12.8l-3 .6.6-3 7.2-7.2ZM8.9 4.7l2.4 2.4" />,
  empty: <><rect x="2.25" y="3.25" width="11.5" height="9.5" rx="2" /><path d="M2.5 9h3l1 1.5h3l1-1.5h3" /></>,
  filter: <path d="M2.25 3.25h11.5L9.5 8.4v4.85h-3V8.4L2.25 3.25Z" />,
  timeline: <><path d="M2 4.5h12M2 11.5h12" /><circle cx="5.25" cy="4.5" r="1.6" fill="currentColor" stroke="none" /><circle cx="11.75" cy="4.5" r="1.6" fill="currentColor" stroke="none" /><circle cx="8.25" cy="11.5" r="1.6" fill="currentColor" stroke="none" /></>,
  goal: <><path d="M3.75 14V2.5" /><path d="M3.75 3.25h8.5L10.5 6l1.75 2.75h-8.5" /></>,
  hide: <path d="M2.75 8h7m-3-3 3 3-3 3M13.25 3v10" />,
  home: <path d="M2.5 7.25 8 2.6l5.5 4.65v5a1.25 1.25 0 0 1-1.25 1.25h-8.5a1.25 1.25 0 0 1-1.25-1.25v-5ZM8 10.5v3" />,
  keys: <><rect x="1.75" y="4" width="12.5" height="8" rx="1.75" /><path d="M4.5 6.75h.01M7 6.75h.01M9.5 6.75h.01M11.75 6.75h.01M5.25 9.5h5.5" /></>,
  link: <path d="M6.75 9.25a2.6 2.6 0 0 0 3.7 0l2.2-2.2a2.6 2.6 0 0 0-3.7-3.7l-.7.7M9.25 6.75a2.6 2.6 0 0 0-3.7 0l-2.2 2.2a2.6 2.6 0 0 0 3.7 3.7l.7-.7" />,
  lists: <path d="M5.75 4h8M5.75 8h8M5.75 12h8M2.4 4h.01M2.4 8h.01M2.4 12h.01" />,
  lock: <><rect x="3.25" y="7" width="9.5" height="6.25" rx="1.5" /><path d="M5.25 7V5.1a2.75 2.75 0 0 1 5.5 0V7" /></>,
  mail: <><rect x="2" y="3.5" width="12" height="9" rx="1.75" /><path d="m2.75 5 5.25 4 5.25-4" /></>,
  menu: <path d="M2.25 4.5h11.5M2.25 8h11.5M2.25 11.5h11.5" />,
  clip: <path d="m13 7.4-5.1 5.1a3 3 0 0 1-4.25-4.25l5.3-5.3a2 2 0 0 1 2.85 2.85l-5.2 5.2a1 1 0 0 1-1.45-1.45l4.6-4.6" />,
  minus: <path d="M3 4.5h10M6.25 4.5V3h3.5v1.5M4.25 4.5l.6 8.5h6.3l.6-8.5M6.75 7v3.5M9.25 7v3.5" />,
  mine: <><circle cx="8" cy="5.4" r="2.65" /><path d="M2.9 13.5c.5-2.6 2.5-4 5.1-4s4.6 1.4 5.1 4" /></>,
  next: <path d="M6.25 3.75 10.5 8l-4.25 4.25" />,
  open: <path d="m4 6.25 4 4 4-4" />,
  out: <path d="M6.75 3.75h-3v8.5h8.5v-3M9.25 3.25h3.5v3.5M12.5 3.5 7.5 8.5" />,
  page: <><path d="M4 2.5h5l3.25 3.25v6.5a1.25 1.25 0 0 1-1.25 1.25H4a1.25 1.25 0 0 1-1.25-1.25v-8.5A1.25 1.25 0 0 1 4 2.5Z" transform="translate(.5)" /><path d="M5.5 8h5M5.5 10.75h3" /></>,
  people: <><circle cx="6" cy="5.5" r="2.4" /><path d="M1.75 13c.4-2.3 2-3.5 4.25-3.5s3.85 1.2 4.25 3.5M10.4 3.35a2.4 2.4 0 0 1 0 4.3M12 9.9c1.2.5 2 1.5 2.25 3.1" /></>,
  search: <><circle cx="7" cy="7" r="4.4" /><path d="m10.4 10.4 3.35 3.35" /></>,
  session: <><rect x="2.5" y="3.5" width="11" height="9" /><path d="m5 6.5 2 1.75L5 10M8.5 10H11" /></>,
  side: <><rect x="2.25" y="3.25" width="11.5" height="9.5" rx="2" /><path d="M6.25 3.25v9.5" /></>,
  star: <path d="m8 2.1 1.8 3.75 4.1.55-3 2.85.75 4.1L8 11.35l-3.65 2 .75-4.1-3-2.85 4.1-.55L8 2.1Z" />,
  tag: <><path d="M2.5 3.75v3.6c0 .35.14.68.38.92l5.1 5.1a1.3 1.3 0 0 0 1.84 0l3.55-3.55a1.3 1.3 0 0 0 0-1.84l-5.1-5.1a1.3 1.3 0 0 0-.92-.38h-3.6c-.7 0-1.25.55-1.25 1.25Z" /><path d="M5.5 5.5h.01" /></>,
  theme: <><circle cx="8" cy="8" r="5.5" /><path d="M8 2.5a5.5 5.5 0 0 1 0 11Z" fill="currentColor" /></>,
  up: <path d="M8 12.75v-9.5m-4 4 4-4 4 4" />,
  urgent: <><circle cx="8" cy="8" r="5.75" /><path d="M8 4.9v3.6M8 11.05h.01" /></>,
  waits: <path d="M4.25 2.75h7.5M4.25 13.25h7.5M5.25 2.75v1.6L8 8l2.75-3.65v-1.6M5.25 13.25v-1.6L8 8l2.75 3.65v1.6" />,
} satisfies Record<string, ReactNode>;

export type IconName = keyof typeof DRAWN;

/** `isMark`: it stands before an item, as the signs of the lists do. */
export function Icon({ is, filled, isMark }: { is: IconName; filled?: boolean; isMark?: boolean }) {
  return (
    <svg className={isMark ? "icon mark over" : "icon"} viewBox="0 0 16 16" aria-hidden="true" fill={filled ? "currentColor" : "none"} stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
      {DRAWN[is]}
    </svg>
  );
}

/** The mark of the product, which `mark.css` draws. */
export const Mark = () => <i className="our-mark" aria-hidden="true" />;
