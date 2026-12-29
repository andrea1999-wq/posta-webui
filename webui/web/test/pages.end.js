// Runs the cases of the files before it, and leaves how they went in the page.
for (const [name, run] of Object.entries(cases)) {
  try {
    await run();
    results.push([name, '']);
  } catch (e) {
    results.push([name, String(e?.message ?? e)]);
  }
}
document.getElementById('results').textContent = JSON.stringify(results);
