// Whole-text ceiling harness: reads the whole file into one JS string and
// hands it to one NSH Editor as `value`, then measures a one-character edit
// and a save (whole text back out and written).
import { host, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Button, Editor } from "nsh/base";
import type { EditorRef } from "nsh/base";
import { Bench } from "large-file-native";

type Params = {
  path?: string;
  savePath?: string;
  resultPath?: string;
};

const hostParams: Params = host.params as Params;
let params: Params = hostParams;
let autoMode = false;
if (!params.path) {
  // Under `nsh run` (no embedding host parameters) the driver writes the
  // scenario here so the standalone desktop host measures the same harness.
  try {
    const fixtures = Bench.fixturesDir();
    const scenario = JSON.parse(
      Bench.readSmallFile(`${fixtures}/../auto-scenario.json`),
    ) as Params;
    params = scenario;
    autoMode = !!scenario.path;
  } catch {
    // Interactive mode with no scenario: the buttons do nothing until Load.
  }
}

function writeResult(result: Record<string, unknown>) {
  if (!params.resultPath) return;
  try {
    Bench.writeText(params.resultPath, JSON.stringify(result));
  } catch {
    // The result file is evidence only; a failure here must not hide the run.
  }
}

function Ceiling() {
  const status = signal("idle");
  const text = signal("");
  const showEditor = signal(false);
  const metrics = signal<Record<string, unknown>>({});
  let editor: EditorRef | undefined;
  let editStart = 0;
  let editCallbackAt = 0;

  function publish(next: Record<string, unknown>, nextStatus: string) {
    const peakRssKb = Bench.peakRssKb();
    const rssKb = Bench.rssKb();
    const merged = {
      ...metrics(),
      ...next,
      autoState: nextStatus,
      peakRssKb,
      rssKb,
    };
    metrics.set(merged);
    writeResult(merged);
    status.set(nextStatus);
  }

  function load() {
    status.set("loading");
    try {
      Bench.evictCache(params.path ?? "");
    } catch {
      // Cold-open eviction is best effort.
    }
    const t0 = performance.now();
    let info;
    try {
      info = Bench.readText(params.path ?? "");
    } catch (e) {
      publish(
        {
          path: params.path,
          stage: "read",
          error: String(e),
        },
        "failed",
      );
      return;
    }
    const t1 = performance.now();
    const rssAfterReadKb = Bench.rssKb();
    const peakAfterReadKb = Bench.peakRssKb();
    text.set(info.text);
    showEditor.set(true);
    const t2 = performance.now();
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        const t3 = performance.now();
        publish(
          {
            path: params.path,
            bytes: info.bytes,
            rustReadMs: info.rustReadMs,
            readMs: t1 - t0,
            setValueMs: t2 - t1,
            mountMs: t3 - t2,
            openMs: t3 - t0,
            rssAfterReadKb,
            peakAfterReadKb,
            valueLength: info.text.length,
          },
          "loaded",
        );
        if (autoMode) {
          requestAnimationFrame(() => edit());
        }
      });
    });
  }

  function edit() {
    status.set("editing");
    editStart = performance.now();
    editCallbackAt = 0;
    try {
      editor?.insert("x");
    } catch (e) {
      publish({ stage: "edit", error: String(e) }, "failed");
      return;
    }
    requestAnimationFrame(() => {
      const done = performance.now();
      publish(
        {
          editCallbackMs: editCallbackAt ? editCallbackAt - editStart : null,
          editMs: done - editStart,
        },
        "edited",
      );
      if (autoMode) {
        requestAnimationFrame(() => {
          void save();
        });
      }
    });
  }

  async function save() {
    status.set("saving");
    const start = performance.now();
    try {
      if (!editor) throw new Error("editor ref is not ready");
      const value = await editor.value();
      const valueMs = performance.now() - start;
      const res = Bench.writeText(params.savePath ?? "", value);
      const totalMs = performance.now() - start;
      publish(
        {
          saveValueMs: valueMs,
          saveWriteMs: res.rustWriteMs,
          saveMs: totalMs,
          savedBytes: res.bytes,
          savedValueLength: value.length,
        },
        "saved",
      );
    } catch (e) {
      publish({ stage: "save", error: String(e) }, "failed");
    }
  }

  if (autoMode) {
    requestAnimationFrame(() => {
      requestAnimationFrame(() => load());
    });
  }

  return (
    <View class="flex-1 gap-2 bg-background p-3">
      <View class="flex-row items-center gap-2">
        <Button onPress={load}>
          <Text>Load</Text>
        </Button>
        <Button onPress={edit}>
          <Text>Edit</Text>
        </Button>
        <Button onPress={save}>
          <Text>Save</Text>
        </Button>
        <Text class="text-foreground">{status()}</Text>
      </View>
      <View class="flex-1">
        <If when={showEditor()}>
          <Editor
            testID="editor"
            ref={(r) => {
              editor = r;
            }}
            value={text()}
            language="rust"
            lineNumbers={true}
            onChange={({ value }) => {
              if (editStart) {
                editCallbackAt = performance.now();
                editStart = 0;
              }
              text.set(value);
            }}
            class="flex-1"
          />
        </If>
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <Ceiling />
  </Window>
));
