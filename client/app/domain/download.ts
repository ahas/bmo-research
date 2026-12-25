/** A value saved on the reader's machine as a file of indented JSON. */
export function downloadJson(filename: string, value: unknown): void {
  const url = URL.createObjectURL(new Blob([`${JSON.stringify(value, null, 2)}\n`], { type: "application/json" }));
  const link = document.createElement("a");

  link.href = url;
  link.download = filename.replace(/[/\\]/g, "-");
  link.click();
  URL.revokeObjectURL(url);
}
