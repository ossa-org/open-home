import { Component, type ReactNode } from "react";
import { t } from "./i18n";
import { push, welcome } from "./styles";

/** Replaces a broken screen with a way back. */
export class Crash extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  render() {
    if (!this.state.failed) {
      return this.props.children;
    }
    return (
      <main className={`${welcome} min-h-dvh`}>
        <p>{t("Something went wrong")}</p>
        <button type="button" className={push("main")} onClick={() => window.location.assign("/")}>
          {t("Reload")}
        </button>
      </main>
    );
  }
}
