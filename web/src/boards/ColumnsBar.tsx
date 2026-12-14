import { Minus, Plus } from "lucide-react";
import { t } from "../i18n";
import { fewestColumns } from "./layout";

type ColumnsBarProps = {
  columns: number | undefined;
  shown: number;
  most: number;
  onChange: (columns: number | undefined) => void;
};

/**
 * How fine the grid of a dashboard is. Fewer columns make larger widgets. The middle gives the places
 * back to the portal, and says so while it has them.
 */
export function ColumnsBar({ columns, shown, most, onChange }: ColumnsBarProps) {
  const now = columns ?? shown;
  return (
    <div className="controls columns-bar" role="group" aria-label={t("Grid")}>
      <button
        type="button"
        className="control"
        aria-label={t("Fewer columns")}
        title={t("Fewer columns")}
        disabled={now <= fewestColumns}
        onClick={() => onChange(Math.min(most, now - 2))}
      >
        <Minus size={18} />
      </button>
      <button
        type="button"
        className="columns-now"
        title={t("Arrange automatically")}
        disabled={columns === undefined}
        onClick={() => onChange(undefined)}
      >
        <strong>{columns === undefined ? t("Automatic") : t("Columns: {{count}}", { count: columns })}</strong>
        {columns !== undefined && <span>{t("Arrange automatically")}</span>}
      </button>
      <button
        type="button"
        className="control"
        aria-label={t("More columns")}
        title={t("More columns")}
        disabled={now >= most}
        onClick={() => onChange(Math.min(most, now + 2))}
      >
        <Plus size={18} />
      </button>
    </div>
  );
}
