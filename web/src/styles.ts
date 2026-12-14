const PUSH =
  "inline-flex h-10 min-w-26 cursor-pointer items-center justify-center rounded-lg px-4.5 font-medium whitespace-nowrap active:not-disabled:brightness-88 disabled:cursor-default disabled:opacity-45 data-[disabled=true]:opacity-45 has-[.file:focus-visible]:outline-3 has-[.file:focus-visible]:outline-focus/60";

const TONES = {
  plain: "bg-press text-normal",
  main: "bg-accent text-paper",
  danger: "bg-danger text-paper",
  remove: "bg-press text-danger",
};

/** A button with words on it. The main one of a screen stands out, and `remove` asks before `danger` does. */
export const push = (tone: keyof typeof TONES = "plain", isWide = false) =>
  `${PUSH} ${TONES[tone]} ${isWide ? "h-11 w-full" : ""}`.trim();

const CONTROL = "grid place-items-center disabled:text-normal disabled:opacity-30";
const CONTROL_TONES = { plain: "hover:not-disabled:bg-hover", main: "bg-accent text-paper disabled:bg-press" };
const CONTROL_SIZES = {
  large: { plain: "h-12 w-14 rounded-4xl", main: "h-12 w-19 rounded-4xl" },
  small: { plain: "h-11 w-14 min-w-0 flex-[0_1_48px] rounded-3xl", main: "h-11 w-19 min-w-0 flex-[0_1_64px] rounded-3xl" },
};

/** A button with an icon among others in a row. The small ones are on widgets and share the width. */
export const control = (tone: keyof typeof CONTROL_TONES = "plain", size: keyof typeof CONTROL_SIZES = "large") =>
  `${CONTROL} ${CONTROL_TONES[tone]} ${CONTROL_SIZES[size][tone]}`;

export const controls = "flex gap-1 rounded-full border-[0.5px] border-line bg-raised p-1.25 backdrop-blur-xl backdrop-saturate-160";

/** A button with an icon in the bar on top. */
export const tool =
  "grid size-10 flex-none place-items-center rounded-lg text-soft hover:bg-hover active:bg-press active:text-normal";

export const field =
  "h-11 w-full rounded-lg border-0 bg-hover px-3.5 py-0 text-center text-lg text-ellipsis placeholder:text-soft";

/** What went wrong. It takes no place as long as nothing did. */
export const problemText = "text-balance text-signal empty:hidden";

export const form = "grid w-full justify-items-center gap-3";

/** The buttons that end a dialog, all of one width. */
export const ending = "mt-2 grid w-full auto-cols-[1fr] grid-flow-col gap-2.5 *:min-w-0";

export const screen = "flex min-h-dvh min-w-0 flex-1 flex-col";

/** A few words in the middle of an empty screen. */
export const welcome =
  "grid flex-1 place-content-center justify-items-center gap-6 px-(--edge) py-6 text-center text-soft";

export const page =
  "mx-auto grid w-[min(520px,100%)] gap-8 px-(--edge) pt-7 pb-[calc(48px+env(safe-area-inset-bottom))]";

/** Rows on one plate. */
export const plate = "w-full overflow-hidden rounded-2xl bg-tile empty:hidden";

/** A choice between a few, side by side. Where it stands is up to the place. */
export const tabs =
  "grid flex-none auto-cols-[1fr] grid-flow-col rounded-lg bg-hover p-0.75 max-[421px]:flex *:grid *:h-8.5 *:place-items-center *:rounded-[9px] *:text-md *:text-soft max-[421px]:*:flex-auto max-[421px]:*:px-1 max-[421px]:*:text-sm max-[421px]:*:whitespace-nowrap *:aria-[current]:bg-raised *:aria-[current]:text-normal *:aria-pressed:bg-raised *:aria-pressed:text-normal";

export const plates = "grid w-full gap-2 *:overflow-hidden *:rounded-2xl *:bg-tile";

export const stepRemove = "col-span-full h-10.5 w-full border-t-[0.5px] border-line text-danger hover:bg-hover";
