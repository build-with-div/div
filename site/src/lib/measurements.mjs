// The feature page and the support tables share one measured set of pages.
// Never sum per-property counts. A page can mention many properties.
export function webMeasurements({ areas, profiles, commit, date }) {
  const groups = [
    ['Main set of web layout tests', areas.filter((row) => row.suite === 'expanded')],
    ...areas.filter((row) => row.suite === 'coverage').map((row) => [
      ({ css_grid: 'CSS grid tests', html_dialog: 'HTML dialog tests' })[row.area] ?? row.area,
      [row],
    ]),
  ];
  return groups.map(([name, rows]) => {
    if (!rows.length || !profiles.length) throw new Error(`Missing measurements for ${name}`);
    let exact = 0;
    let total = 0;
    for (const row of rows) {
      const pages = row.profiles[profiles[0].name]?.[1];
      for (const profile of profiles) {
        const [matches, count] = row.profiles[profile.name] ?? [];
        if (!Number.isInteger(count) || count <= 0 || count !== pages ||
            !Number.isInteger(matches) || matches < 0 || matches > count) {
          throw new Error(`Incomplete comparison for ${row.area} at ${profile.name}`);
        }
        exact += matches;
        total += count;
      }
    }
    const pages = (total / profiles.length).toLocaleString('en-US');
    return { name, about: `${pages} pages, each at ${profiles.length} display scales`, exact, total, date, commit };
  });
}
