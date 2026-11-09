import type { GitStats } from "../types";

export function GitAuthorTable({ stats }: { stats: GitStats[] }) {
  return (
    <table className="tools">
      <thead>
        <tr>
          <th>Autor</th>
          <th>Commits</th>
          <th>Archivos</th>
          <th>+</th>
          <th>−</th>
        </tr>
      </thead>
      <tbody>
        {stats.map((s) => (
          <tr key={s.authorEmail}>
            <td title={s.authorEmail}>{s.authorName}</td>
            <td>{s.commits}</td>
            <td>{s.files}</td>
            <td className="git-add">+{s.added}</td>
            <td className="git-del">−{s.removed}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
