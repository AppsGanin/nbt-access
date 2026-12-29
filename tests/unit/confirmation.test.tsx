import { expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { I18nProvider } from "../../src/i18n";
import { FormatVolume } from "../../src/components/FormatVolume";
import { drive } from "../volumes";
const disk = drive("ALPHA");
function render(
  volume: import("../../src/useSnapshot").Volume | undefined,
  busy = false,
) {
  return renderToStaticMarkup(
    <I18nProvider>
      <FormatVolume
        volume={volume}
        busy={busy}
        onFormat={() => {
          throw Error("unexpected operation");
        }}
      />
    </I18nProvider>,
  );
}
it("renders an unchecked consent for the exact disk", () => {
  const html = render(disk);
  expect(html).toContain(disk.path);
  expect(html).toContain("test-ALPHA");
  expect(html).toContain('type="checkbox"');
  expect(html).not.toContain('checked=""');
});
it("omits destructive dialog without a writable disk", () => {
  for (const volume of [
    undefined,
    { ...disk, read_only: true },
    { ...disk, target: null },
  ]) {
    const html = render(volume);
    expect(html).not.toContain("<dialog");
    expect(html).toContain("disabled");
  }
});
