// An element <tag> with the attributes <attrs> and the children <kids>.
const h = (tag, attrs, ...kids) => {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) if (v !== null && v !== undefined) el.setAttribute(k, v);
  el.append(...kids.flat(Infinity).filter(k => k !== null && k !== undefined));
  return el;
};

// A board's page in a frame, drawn at the board's own size (w by h) and
// scaled into a box: the frame stays live HTML, so a larger scale shows it
// sharp. A page that a server gives runs a frame's scripts in a sandbox that
// cannot reach the page or the server. A page that is a file has no sandbox:
// Chrome refuses a sandboxed frame there the files beside it, and there is no
// server to reach. `boardFrame` makes the frame and its box, and
// `scaleFrame` scales the frame and sizes the box to match.
// With no src, the frame loads nothing until the caller sets one. A `lazy`
// frame loads when it is scrolled near.
const frameSandbox = location.protocol === "file:" ? null : "allow-scripts";
function boardFrame(src, w, h, lazy) {
  const frame = document.createElement("iframe");
  if (frameSandbox) frame.setAttribute("sandbox", frameSandbox);
  if (lazy) frame.setAttribute("loading", "lazy");
  frame.setAttribute("title", src);
  frame.setAttribute("width", w);
  frame.setAttribute("height", h);
  if (src) frame.setAttribute("src", src);
  // A frame whose color scheme differs from its page's gets an opaque white
  // ground, which shows around a board's rounded corners in a dark page. A
  // board's page names no scheme.
  Object.assign(frame.style, {display: "block", border: "0", background: "transparent", colorScheme: "normal", transformOrigin: "0 0"});
  const box = document.createElement("div");
  box.className = "frame";
  box.append(frame);
  return {frame, box};
}
function scaleFrame(drawn, w, h, s) {
  drawn.frame.setAttribute("width", w);
  drawn.frame.setAttribute("height", h);
  drawn.frame.style.transform = "scale(" + s + ")";
  drawn.box.style.width = Math.round(w * s) + "px";
  drawn.box.style.height = Math.round(h * s) + "px";
}
