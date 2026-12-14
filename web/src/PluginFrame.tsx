import { useEffect, useRef, type IframeHTMLAttributes } from "react";
import { useDegrees } from "./degrees";
import { language } from "./i18n";
import { THEMES, useLook } from "./look";

const VERSION = 1;

type FrameProps = IframeHTMLAttributes<HTMLIFrameElement> & { onOpen?: () => void };

/**
 * A page of a plugin. It cannot reach the portal, so it is told how the portal looks, which
 * language it speaks and what it shows temperatures in: in the name of its frame before it draws, and in a message when that changes. A
 * widget can ask for the page of its thing. It is heard only right after a person touched it, so no
 * plugin takes anybody anywhere by itself.
 */
export function PluginFrame({ onOpen, ...props }: FrameProps) {
  const frame = useRef<HTMLIFrameElement>(null);
  const { theme, mode } = useLook();
  const degrees = useDegrees();
  const { light, dark } = THEMES[theme];
  const home = JSON.stringify({ openHome: VERSION, mode, light, dark, language: language(), degrees });
  const tell = () => frame.current?.contentWindow?.postMessage(JSON.parse(home), "*");

  useEffect(tell, [home]);
  useEffect(() => {
    const hear = ({ source, data }: MessageEvent) => {
      const isOurs = source !== null && source === frame.current?.contentWindow;
      if (isOurs && data?.openHome === VERSION && data.open === true && navigator.userActivation?.isActive) {
        onOpen?.();
      }
    };
    window.addEventListener("message", hear);
    return () => window.removeEventListener("message", hear);
  }, [onOpen]);

  return <iframe ref={frame} name={home} onLoad={tell} {...props} />;
}
