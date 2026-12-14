import { useEffect } from "react";
import { toast, Toaster } from "sonner";
import { t } from "./i18n";
import { useDark } from "./look";
import { useThings } from "./things/store";

const AWAY = "away";

/** Says what went wrong. The same problem again takes the place of the one before it. */
export const tellProblem = (problem: string) => void toast.error(problem, { id: problem });

/** Short messages in the corner. The one about a lost connection stays until it is back. */
export function Toasts() {
  const { connected } = useThings();
  const isDark = useDark();

  useEffect(() => {
    if (!connected) {
      toast.loading(t("Can’t reach Open Home"), { id: AWAY, description: t("Reconnecting"), duration: Infinity });
    }
    return () => void toast.dismiss(AWAY);
  }, [connected]);

  return (
    <Toaster
      position="bottom-right"
      theme={isDark ? "dark" : "light"}
      containerAriaLabel={t("Messages")}
      offset={20}
      mobileOffset={{ bottom: "calc(16px + env(safe-area-inset-bottom))", left: 16, right: 16 }}
    />
  );
}
