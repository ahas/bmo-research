// Draws a page's chart places in the archive reader's house theme, as `bmo-ui`'s chart module does.
// The page's script tag imports `expressionInterpreter` ahead of these lines.
const places = document.querySelectorAll("div.chart");
const dark = window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches;
const series = dark
  ? ["#3987e5", "#d95926", "#199e70", "#c98500", "#d55181", "#008300", "#9085e9", "#e66767"]
  : ["#2a78d6", "#eb6834", "#1baf7a", "#eda100", "#e87ba4", "#008300", "#4a3aa7", "#e34948"];
const pen = document.createElement("canvas").getContext("2d");
const refuse = async () => {
  throw new Error("a chart loads nothing");
};

// Words and rules take the colour of the text around the chart, so they read on any ground.
function theme(font, fit) {
  const ink = "currentColor";
  const quiet = {
    labelColor: ink,
    labelFontSize: 14,
    labelOpacity: 0.75,
    titleColor: ink,
    titleFontSize: 14,
    titleFontWeight: 400,
    titleOpacity: 0.75
  };
  return {
    background: "transparent",
    font,
    numberFormat: ",.12~g",
    mark: { color: series[0] },
    range: { category: series },
    axis: { ...quiet, domain: false, ticks: false, gridColor: ink, gridOpacity: 0.12, gridWidth: 1, labelPadding: 8 },
    ...(fit.level ? { axisXDiscrete: { labelAngle: 0 } } : {}),
    legend: { ...quiet, orient: "top", ...fit.legend },
    header: { labelColor: ink, titleColor: ink, titleFontWeight: 600 },
    title: { color: ink, subtitleColor: ink, fontWeight: 600 },
    view: { stroke: "transparent" },
    bar: { cornerRadiusEnd: 3 },
    line: { strokeWidth: 2 },
    rule: { color: ink },
    text: { color: ink, fontSize: 14 }
  };
}

function scaleOf(view, name) {
  try {
    return view.scale(name);
  } catch {
    return null;
  }
}

// Whether the names under the bands stand level, and how a legend too wide for one row is broken.
function fitOf(view, font, width) {
  pen.font = `14px ${font}`;
  const wide = (name) => pen.measureText(String(name)).width;
  const foot = scaleOf(view, "x");
  const band = foot && foot.step ? foot.step() - 4 : null;
  const fit = { level: band === null || foot.domain().every((name) => wide(name) <= band) };
  const colours = scaleOf(view, "color");
  const entries = colours ? colours.domain().map((name) => wide(name) + 28) : [];
  const across = width - 64;
  if (entries.reduce((sum, entry) => sum + entry, 0) > across) {
    const columns = Math.max(1, Math.floor(across / Math.max(...entries)));
    fit.legend = { columns, labelLimit: Math.floor(across / columns) - 28 };
  }
  return fit;
}

// The chart of a spec drawn into the element; thrown where Vega refuses it, which it may only tell its logger.
async function rendered(element, spec, config) {
  const { vega, vegaEmbed } = window;
  let failed = false;
  const result = await vegaEmbed(element, spec, {
    mode: "vega-lite",
    renderer: "svg",
    actions: false,
    tooltip: false,
    defaultStyle: false,
    ast: true,
    expr: expressionInterpreter,
    loader: { ...vega.loader(), load: refuse, sanitize: refuse },
    logger: vega.logger(vega.Error, undefined, () => {
      failed = true;
    }),
    config
  });
  if (failed) {
    result.finalize();
    throw new Error("a chart Vega cannot draw");
  }
  return result;
}

// A chart of one view takes its column's width. Its title and subtitle stand over it as words of the page,
// which wrap where Vega's own would be cut.
async function draw(place, width) {
  const spec = JSON.parse(place.querySelector("pre").textContent);
  for (const key of ["$schema", "background", "config", "usermeta"]) delete spec[key];
  const heading = spec.title && spec.title.text !== undefined ? spec.title : { text: spec.title };
  delete spec.title;
  const encoding = spec.encoding || {};
  const oneView = ("mark" in spec || "layer" in spec) && !["row", "column", "facet"].some((c) => c in encoding);
  if (oneView) {
    spec.width = width;
    spec.autosize = { type: "fit-x", contains: "padding" };
    if (spec.height === "container") delete spec.height;
  }
  const figure = document.createElement("div");
  for (const [name, said] of [["title", heading.text], ["subtitle", heading.subtitle]]) {
    const words = [said].flat().filter((one) => typeof one === "string").join(" ");
    if (!words) continue;
    const line = figure.appendChild(document.createElement("div"));
    line.className = `chart-${name}`;
    line.textContent = words;
  }
  const drawing = figure.appendChild(document.createElement("div"));
  const font = getComputedStyle(place).fontFamily;
  let result = await rendered(drawing, spec, theme(font, { level: oneView }));
  if (oneView) {
    const fit = fitOf(result.view, font, width);
    if (!fit.level || fit.legend) {
      result.finalize();
      result = await rendered(drawing, spec, theme(font, fit));
    }
  }
  return { figure, result };
}

if (window.vegaEmbed) {
  await document.fonts.ready;
  // A place is drawn once it is laid out, so the hidden language side is drawn when it is shown, and again
  // when its width changes. One that cannot be drawn stays the code it was written as.
  for (const place of places) {
    let width = 0;
    let standing = null;
    let queue = Promise.resolve();
    new ResizeObserver(() => {
      const across = place.clientWidth;
      if (!across || across === width) return;
      width = across;
      queue = queue.then(async () => {
        const drawn = await draw(place, across).catch(() => null);
        standing?.result.finalize();
        standing?.figure.remove();
        standing = drawn;
        if (drawn) place.append(drawn.figure);
        place.toggleAttribute("data-drawn", drawn !== null);
      });
    }).observe(place);
  }
}
