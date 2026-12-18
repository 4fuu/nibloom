// Drives ceiling.tsx for the scenario written by the q1 driver script in
// .amp/in/orb-backup. The driver runs one size per process so peak RSS is
// that size's alone.
import { open, test } from "nsh/test";
import { Bench } from "large-file-native";

type Scenario = {
  name: string;
  fixture: string;
  savePath: string;
  resultPath: string;
};

test(
  "ceiling",
  async () => {
    const fixtures = Bench.fixturesDir();
    const scenario: Scenario = JSON.parse(
      Bench.readSmallFile(`${fixtures}/../scenario.json`),
    );
    const app = await open("./ceiling.tsx", {
      host: {
        params: {
          path: `${fixtures}/${scenario.fixture}`,
          savePath: scenario.savePath,
          resultPath: scenario.resultPath,
        },
      },
    });
    await app.press("Load");
    await app.waitFor("text:/^(loaded|failed)$/", { timeout: 300000 });
    if (app.shows("text:/^loaded$/")) {
      await app.press("Edit");
      await app.waitFor("text:/^(edited|failed)$/", { timeout: 300000 });
      if (app.shows("text:/^edited$/")) {
        await app.press("Save");
        await app.waitFor("text:/^(saved|failed)$/", { timeout: 300000 });
      }
    }
  },
  600000,
);
