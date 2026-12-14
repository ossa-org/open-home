import { useEffect, useRef, type IframeHTMLAttributes } from "react";
import { language } from "./i18n";
import { THEMES, useLook } from "./look";

const VERSION = 1;

/**
 * A page of a plugin. It cannot reach the portal, so it is told how the portal looks and which
 * language it speaks: in the name of its frame before it draws, and in a message when that changes.
 */
export function PluginFrame(props: IframeHTMLAttributes<HTMLIFrameElement>) {
  const frame = useRef<HTMLIFrameElement>(null);
  const { theme, mode } = useLook();
  const { light, dark } = THEMES[theme];
  const home = JSON.stringify({ openHome: VERSION, mode, light, dark, language: language() });
  const tell = () => frame.current?.contentWindow?.postMessage(JSON.parse(home), "*");

  useEffect(tell, [home]);

  return <iframe ref={frame} name={home} onLoad={tell} {...props} />;
}
