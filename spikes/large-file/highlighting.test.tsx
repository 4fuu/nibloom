// Measures Winc's winc-syntax highlighter against NSH's built-in Rust
// highlighter and proves the Winc adapter is registered and drives an NSH
// Editor through register_highlighter / EditorHighlighter.
import { expect, open, test } from "nsh/test";
import { Bench } from "large-file-native";

test(
  "highlighting",
  async () => {
    const fixtures = Bench.fixturesDir();
    const samplePath = `${fixtures}/rust-sample.rs`;
    const largePath = `${fixtures}/source-4mib-real.rs`;

    const coverage = Bench.syntaxCoverage();
    const comparison = Bench.compareHighlight(samplePath);
    const bench = Bench.benchHighlight(largePath);

    const evidence = {
      coverage,
      fidelity: {
        file: "rust-sample.rs",
        ...comparison,
      },
      speed: {
        file: "source-4mib-real.rs",
        profile: "nsh test dev profile (app crate opt-level 0; dependencies opt-level 3)",
        ...bench,
      },
    };
    Bench.writeText(
      `${Bench.repoRoot()}/spikes/large-file/evidence/q3-highlighting.json`,
      JSON.stringify(evidence, null, 2),
    );

    expect(coverage.wincLanguages).toBeGreaterThan(100);
    expect(coverage.wincHighlighting).toBeGreaterThan(50);
    expect(coverage.nshBuiltinLanguages).toBe(55);
    expect(comparison.bytes).toBe(16287);
    expect(comparison.wincTokens).toBeGreaterThan(100);
    expect(comparison.nshTokens).toBeGreaterThan(100);
    expect(comparison.samePercent).toBeGreaterThan(50);
    expect(comparison.sameBytes + comparison.diffBytes).toBeGreaterThan(0);
    expect(bench.bytes).toBe(4193400);
    expect(bench.wincTokens).toBeGreaterThan(1000);
    expect(bench.nshTokens).toBeGreaterThan(1000);
    expect(bench.wincMs).toBeGreaterThan(0);
    expect(bench.nshMs).toBeGreaterThan(0);

    const app = await open("./highlight.tsx", { width: 1280, height: 800 });
    await app.waitFor("text:/highlighter ready/", { timeout: 30000 });
    expect(app.shows("text:/NSH built-in/")).toBe(true);
    expect(app.shows("text:/Winc · winc-syntax/")).toBe(true);
  },
  180000,
);
