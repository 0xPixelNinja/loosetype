import "./table.css";
import type { ReactNode } from "react";

export type TableColumn<T> = {
  id: string;
  title: string;
  cell: (row: T) => ReactNode;
  /** The large first column that names the row. */
  isMain?: boolean;
  /** Icon buttons at the end, shown on pointing and on focus. The title is only read aloud. */
  isAction?: boolean;
};

export type TableProps<T> = {
  label: string;
  columns: readonly TableColumn<T>[];
  rows: readonly T[];
  rowId: (row: T) => string | number;
};

export function Table<T>({ label, columns, rows, rowId }: TableProps<T>) {
  const kind = (column: TableColumn<T>) =>
    column.isMain ? "k-table-main" : column.isAction ? "k-table-action" : undefined;
  return (
    <table className="k-table" aria-label={label}>
      <thead>
        <tr>
          {columns.map((column) => (
            <th key={column.id} scope="col" className={kind(column)}>
              <span className={column.isAction ? "k-hidden" : undefined}>{column.title}</span>
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={rowId(row)}>
            {columns.map((column) =>
              column.isMain ? (
                <th key={column.id} scope="row" className={kind(column)}>
                  {column.cell(row)}
                </th>
              ) : (
                <td key={column.id} className={kind(column)}>
                  {column.cell(row)}
                </td>
              ),
            )}
          </tr>
        ))}
      </tbody>
    </table>
  );
}
