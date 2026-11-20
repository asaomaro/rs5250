// Native public view cells and geometry are the only source of text and coordinates.
const width = 10;
const height = 20;
const font = '16px "Cascadia Mono", Consolas, Menlo, "Noto Sans Mono CJK JP", monospace';
const glyphColors = ['green', 'white', 'red', 'turquoise', 'yellow', 'pink', 'blue'];
const ansi = ['black', 'red', 'green', 'yellow', 'blue', 'pink', 'turquoise', 'white'];
const bright = ansi.map(name => `bright-${name}`);
// DDS GRDATR color codes have a different order from text attributes.
const strokeColors = ['blue', 'green', 'turquoise', 'red', 'pink', 'yellow', 'white', 'white'];

function origin(at, cols) {
  return [at % cols * width, Math.floor(at / cols) * height];
}

function terminalColors() {
  const css = getComputedStyle(document.documentElement);
  return Object.fromEntries(['background', 'track', 'control', ...ansi, ...bright].map(name => [
    name, css.getPropertyValue(`--term-${name}`).trim(),
  ]));
}

function drawContents(context, screen, colors, blinkVisible) {
  for (const [at, [, span, color, style]] of screen.cells.entries()) {
    if (span === 0 || (style & 1) === 0) continue;
    const [x, y] = origin(at, screen.cols);
    context.fillStyle = colors[glyphColors[color]];
    context.fillRect(x, y, span * width, height);
  }
  for (const [at, [glyph, span, color, style]] of screen.cells.entries()) {
    if (span === 0 || ((style & 4) !== 0 && !blinkVisible)) continue;
    const [x, y] = origin(at, screen.cols);
    const ink = colors[glyphColors[color]];
    context.fillStyle = style & 1 ? colors.background : ink;
    if (glyph && glyph !== ' ') context.fillText(glyph, x, y + 15, span * width);
    if (style & 2) context.fillRect(x, y + height - 2, span * width, 1);
  }
  for (const [at, [, , color, style]] of screen.cells.entries()) {
    if (!(style & 8)) continue;
    const [x, y] = origin(at, screen.cols);
    context.fillStyle = style & 1 ? colors.background : colors[glyphColors[color]];
    if (at % screen.cols === 0 || !(screen.cells[at - 1][3] & 8)) {
      context.fillRect(x, y + height - 3, 1, 2);
    }
    context.fillRect(x + width - 1, y + height - 3, 1, 2);
  }
}

function drawGrid(context, screen, colors) {
  for (const [at, side, stroke] of screen.grid) {
    const [left, top] = origin(at, screen.cols);
    const horizontal = side === 'top' || side === 'bottom';
    const x = left + (side === 'right' ? width - .5 : .5);
    const y = top + (side === 'bottom' ? height - .5 : .5);
    const style = stroke?.[1];
    const color = stroke?.[0];
    context.strokeStyle = stroke
      ? colors[color >= 1 && color <= 16 ? strokeColors[(color - 1) % 8] : 'white']
      : colors.control;
    context.lineWidth = style === 1 || style === 9 ? 2 : 1;
    context.setLineDash(style === 3 ? [1, 2] : [8, 9, 10].includes(style) ? [4, 2] : []);
    context.beginPath();
    context.moveTo(x, y);
    context.lineTo(x + (horizontal ? width - 1 : 0), y + (horizontal ? 0 : height - 1));
    if (style === 2 || style === 10) {
      const inward = (side === 'right' || side === 'bottom') ? -2 : 2;
      const dx = horizontal ? 0 : inward;
      const dy = horizontal ? inward : 0;
      context.moveTo(x + dx, y + dy);
      context.lineTo(x + dx + (horizontal ? width - 1 : 0), y + dy + (horizontal ? 0 : height - 1));
    }
    context.stroke();
  }
  context.setLineDash([]);
}

function drawChoices(context, screen, colors) {
  // Window borders already exist in the masked physical cells, including authored blank frames.
  context.lineWidth = 1;
  for (const field of screen.selections) {
    for (const choice of field.choices) {
      const [x, y] = origin(choice.origin, screen.cols);
      context.strokeStyle = choice.available ? colors.control : colors.track;
      if (choice.focused) context.strokeRect(x + .5, y + .5, width - 1, height - 1);
      if (choice.selected) {
        context.fillStyle = colors.yellow;
        context.fillRect(x + 2, y + 4, 3, 3);
      }
    }
  }
}

function bars(screen) {
  const standalone = screen.scrollbars.map((bar, index) => ({bar, index, attached: false}));
  return standalone.concat(screen.selections.flatMap(({bar}, index) => (
    bar ? [{bar, index, attached: true}] : []
  )));
}

function drawBars(context, screen, colors) {
  for (const [at, axis, paint] of screen.scrollbar_glyphs) {
    const [x, y] = origin(at, screen.cols);
    context.fillStyle = paint === 'thumb' ? colors.control : colors.track;
    context.fillRect(x, y, width, height);
    if (paint !== 'previous' && paint !== 'next') continue;
    const towards = paint === 'next' ? 1 : -1;
    const cx = x + width / 2;
    const cy = y + height / 2;
    const dx = axis === 'horizontal' ? towards * 3 : 0;
    const dy = axis === 'vertical' ? towards * 3 : 0;
    context.fillStyle = colors.control;
    context.beginPath();
    context.moveTo(cx + dx, cy + dy);
    context.lineTo(cx - dx + dy, cy - dy - dx);
    context.lineTo(cx - dx - dy, cy - dy + dx);
    context.fill();
  }
}

function surface(canvas, screen, ratio) {
  const source = screen.cols * width;
  const lines = screen.rows * height;
  canvas.width = Math.round(source * ratio);
  canvas.height = Math.round(lines * ratio);
  canvas.style.width = `${source}px`;
  canvas.style.height = `${lines}px`;
  const context = canvas.getContext('2d');
  const colors = terminalColors();
  context.setTransform(canvas.width / source, 0, 0, canvas.height / lines, 0, 0);
  context.font = font;
  context.fillStyle = colors.background;
  context.fillRect(0, 0, source, lines);
  return {context, colors};
}

function caret(context, colors, input, screen, position) {
  const [x, y] = origin(position, screen.cols);
  if (input.dataset.composing === 'true') return;
  if (screen.cursor !== null) {
    context.fillStyle = colors.white;
    context.globalCompositeOperation = 'difference';
    context.fillRect(x, y + (screen.insert ? 10 : 17), width, screen.insert ? 10 : 2);
    context.globalCompositeOperation = 'source-over';
  }
  input.style.left = `${x}px`;
  input.style.top = `${y}px`;
}

function screenText(element, screen, glyph) {
  const rows = [];
  for (let first = 0; first < screen.cells.length; first += screen.cols) {
    rows.push(screen.cells.slice(first, first + screen.cols).map(glyph).join('').trimEnd());
  }
  const accessible = rows.join('\n');
  if (element.textContent !== accessible) element.textContent = accessible;
}

export function draw(canvas, input, text, screen, blinkVisible) {
  const {context, colors} = surface(canvas, screen, window.devicePixelRatio || 1);
  drawContents(context, screen, colors, blinkVisible);
  // DDS strokes and button edges survive physical scrollbar glyph writes in Rust.
  drawBars(context, screen, colors);
  drawChoices(context, screen, colors);
  drawGrid(context, screen, colors);

  caret(context, colors, input, screen, screen.caret_position);
  screenText(text, screen, ([glyph]) => glyph ?? '');
}

const levels = [0, 95, 135, 175, 215, 255];
const style = {reverse: 1, underline: 2, blink: 4, bold: 8, dim: 16, italic: 32, strike: 64, hidden: 256};

export function hasBlink(screen, protocol) {
  const flags = protocol === 'tn5250' ? 3 : 4;
  return screen.cells.some(cell => (cell[flags] & style.blink) !== 0);
}

function ink(color, colors, fallback) {
  if (Array.isArray(color)) return `rgb(${color.join(',')})`;
  if (!Number.isInteger(color)) return fallback;
  if (color < 8) return colors[ansi[color]];
  if (color < 16) return colors[bright[color - 8]];
  if (color < 232) {
    const index = color - 16;
    return `rgb(${levels[Math.floor(index / 36)]},${levels[Math.floor(index / 6) % 6]},${levels[index % 6]})`;
  }
  const grey = 8 + (color - 232) * 10;
  return `rgb(${grey},${grey},${grey})`;
}

/** Use the server's shared TN3270/VT style flags and cell geometry. */
export function drawSaved(canvas, input, text, screen, blinkVisible) {
  const source = screen.cols * width;
  const lines = screen.rows * height;
  // Bound the backing store on high-DPI WebViews at the largest VT dimensions.
  const ratio = Math.min(window.devicePixelRatio || 1, Math.sqrt(16_000_000 / (source * lines)),
    8192 / source, 8192 / lines);
  const {context, colors} = surface(canvas, screen, ratio);
  for (const [at, [, , fg, bg, flags]] of screen.cells.entries()) {
    const fill = flags & style.reverse ? ink(fg, colors, colors.white) : ink(bg, colors, colors.background);
    if (fill === colors.background) continue;
    const [x, y] = origin(at, screen.cols);
    context.fillStyle = fill;
    context.fillRect(x, y, width, height);
  }
  for (const [at, [glyph, span, fg, bg, flags]] of screen.cells.entries()) {
    if (!span || flags & style.hidden || ((flags & style.blink) && !blinkVisible)) continue;
    const [x, y] = origin(at, screen.cols);
    context.fillStyle = flags & style.reverse ? ink(bg, colors, colors.background) : ink(fg, colors, colors.white);
    context.globalAlpha = flags & style.dim ? .55 : 1;
    context.font = `${flags & style.italic ? 'italic ' : ''}${flags & style.bold ? 'bold ' : ''}${font}`;
    if (glyph && glyph !== ' ') context.fillText(glyph, x, y + 15, span * width);
    if (flags & style.underline) context.fillRect(x, y + height - 2, span * width, 1);
    if (flags & style.strike) context.fillRect(x, y + 10, span * width, 1);
  }
  context.globalAlpha = 1;
  caret(context, colors, input, screen, screen.cursor ?? 0);
  screenText(text, screen, ([glyph, span]) => span ? glyph ?? ' ' : '');
}

export function point(canvas, screen, event) {
  const rect = canvas.getBoundingClientRect();
  const col = Math.floor((event.clientX - rect.left) * screen.cols / rect.width);
  const row = Math.floor((event.clientY - rect.top) * screen.rows / rect.height);
  return row >= 0 && row < screen.rows && col >= 0 && col < screen.cols ? {row, column: col} : null;
}

export function scrollbarAt(screen, point) {
  const at = point.row * screen.cols + point.column;
  for (const entry of bars(screen)) {
    const offset = entry.bar.cells.findIndex(cell => cell?.at === at && cell.click);
    if (offset !== -1) return {...entry, offset};
  }
  return null;
}
