import type { Me, Notice } from "../types";

/** The most important thing that is not safe yet, unless the person does not want to hear it. */
export function noticeFor(me: Me): Notice | undefined {
  const all: [Notice, boolean][] = [
    ["password", me.weak],
    ["protection", me.admin && !me.guarded],
  ];
  return all.find(([notice, isTrue]) => isTrue && !me.hidden.includes(notice))?.[0];
}
