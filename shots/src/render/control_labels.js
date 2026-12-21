  // Label ranges come from the DOM because the control's accessible name
  // can join several labels and can spell their words differently.
  function controlLabels(control, bounds) {
    const roles = 'button,link,tab,switch,checkbox,radio,combobox,listbox,textbox,searchbox,slider,spinbutton,progressbar,img';
    const excluded = 'button,a[href],input,select,textarea,progress,meter,svg,img,canvas,[contenteditable],[aria-hidden="true"]'
      + roles.split(',').map(role => ',[role="' + role + '"]').join('');
    const replaced = 'img,svg,canvas,video,iframe,input,textarea,select';
    const sides = ({x, y, width, height}) => ({left: x, top: y, right: x + width, bottom: y + height});
    const meet = (a, b) => ({
      left: Math.max(a.left, b.left), top: Math.max(a.top, b.top),
      right: Math.min(a.right, b.right), bottom: Math.min(a.bottom, b.bottom),
    });
    const hasRoom = r => r.left < r.right && r.top < r.bottom;
    const holds = (outer, inner) => outer && inner.left >= outer.left - 0.05
      && inner.top >= outer.top - 0.05 && inner.right <= outer.right + 0.05
      && inner.bottom <= outer.bottom + 0.05;
    const union = (a, b) => ({
      left: Math.min(a.left, b.left), top: Math.min(a.top, b.top),
      right: Math.max(a.right, b.right), bottom: Math.max(a.bottom, b.bottom),
    });
    const px = (style, property) => {
      const value = style[property];
      const size = parseFloat(value);
      if (!Number.isFinite(size)) {
        throw new Error('Chrome returned ' + JSON.stringify(value) + ' for ' + property
          + '. The label reader requires a numeric length.');
      }
      return size;
    };
    const content = (element, style) => {
      const rect = element.getBoundingClientRect();
      return {
        left: rect.left + px(style, 'borderLeftWidth') + px(style, 'paddingLeft'),
        top: rect.top + px(style, 'borderTopWidth') + px(style, 'paddingTop'),
        right: rect.right - px(style, 'borderRightWidth') - px(style, 'paddingRight'),
        bottom: rect.bottom - px(style, 'borderBottomWidth') - px(style, 'paddingBottom'),
      };
    };
    const opacity = style => Number(style.opacity);
    const alpha = color => {
      if (color.startsWith('rgb(')) return 1;
      if (color.startsWith('rgba(')) return Number(color.slice(5, -1).split(',')[3]);
      return NaN;
    };
    const absent = style => style.display === 'none'
      || style.contentVisibility === 'hidden' || opacity(style) === 0;
    const hasEffects = style => style.filter !== 'none' || style.backdropFilter !== 'none'
      || style.mixBlendMode !== 'normal' || style.clipPath !== 'none' || style.maskImage !== 'none';
    const hasStroke = (style, property) => !['none', 'hidden'].includes(style[property + 'Style'])
      && px(style, property + 'Width') > 0;
    const paintsEdges = style => style.boxShadow !== 'none' || hasStroke(style, 'outline')
      || ['Top', 'Bottom', 'Left', 'Right'].some(edge => hasStroke(style, 'border' + edge));
    const generated = element => ['::before', '::after'].some(pseudo => {
      const style = getComputedStyle(element, pseudo);
      return !absent(style) && style.content !== 'none' && style.content !== 'normal';
    });
    const hasText = element => Array.from(element.childNodes)
      .some(node => node.nodeType === 3 && node.data.trim());
    const controlStyle = getComputedStyle(control);
    const room = meet(sides(bounds), content(control, controlStyle));
    const runs = [];
    const decorations = [];
    let run = null;
    function walk(element, block, style) {
      for (const node of element.childNodes) {
        if (node.nodeType === 3 && style.visibility === 'visible') {
          const range = document.createRange();
          range.selectNodeContents(node);
          const rects = Array.from(range.getClientRects()).filter(hasRoom);
          if (rects.length === 0) continue;
          if (!run || run.block !== block) {
            run = {block, words: '', size: 0, rects: [], cut: false};
            runs.push(run);
          }
          run.words += node.data;
          if (!node.data.trim()) continue;
          run.size = Math.max(run.size, px(style, 'fontSize'));
          for (const r of rects) {
            run.cut ||= !holds(visible(r, element), r);
            run.rects.push(r);
          }
        } else if (node.nodeType === 1) {
          const childStyle = getComputedStyle(node);
          if (absent(childStyle)) continue;
          if (node.tagName === 'BR' && run) run.words += ' ';
          if (node.matches(excluded)) {
            if (childStyle.visibility === 'visible') decorations.push(node.getBoundingClientRect());
            run = null;
            continue;
          }
          const inline = childStyle.display === 'inline' || childStyle.display === 'contents';
          if (!inline) run = null;
          walk(node, inline ? block : node, childStyle);
          if (!inline) run = null;
        }
      }
    }
    walk(control, control, controlStyle);

    const middle = r => (r.top + r.bottom) / 2;
    const labels = runs.filter(run => run.words.trim() && run.rects.length).map(run => {
      const lines = [];
      for (const rect of run.rects.sort((a, b) => middle(a) - middle(b) || a.left - b.left)) {
        const last = lines.at(-1);
        if (last && middle(rect) < last.bottom && middle(last) < rect.bottom) {
          lines[lines.length - 1] = union(last, rect);
        } else {
          lines.push(rect);
        }
      }
      const ink = lines.reduce(union);
      const column = meet(room, content(run.block, getComputedStyle(run.block)));
      return {...run, words: run.words.trim().replace(/\s+/g, ' '), lines, ink, column};
    });
    if (!labels.some(label => label.lines.length > 1)) return null;

    // Find painted elements above the label even when they have no AX entry
    // or ignore pointer events. One plain translucent layer may cover it.
    const others = Array.from(document.querySelectorAll('*'))
      .filter(node => !control.contains(node) && !node.contains(control))
      .map(node => ({node, rect: node.getBoundingClientRect()}))
      .filter(({rect}) => hasRoom(meet(rect, room)));
    function obstruction(area) {
      let dimmer = null;
      for (const {node, rect} of others) {
        const style = getComputedStyle(node);
        if (absent(style) || style.visibility !== 'visible') continue;
        const shown = visible(rect, clippingParent(node, style));
        if (!shown) continue;
        const shared = meet(area, shown);
        if (!hasRoom(shared)) continue;
        const color = alpha(style.backgroundColor);
        const paint = style.backgroundImage !== 'none' ? 'a background image'
          : hasEffects(style) ? 'a filter or mask'
          : paintsEdges(style) ? 'a border, outline or shadow'
          : node.matches(replaced) ? 'an image or field'
          : generated(node) ? 'a pseudo-element'
          : hasText(node) ? 'text'
          : null;
        if (!paint && color === 0) continue;
        const tag = node.tagName.toLowerCase() + (node.classList.length ? '.' + [...node.classList].join('.') : '');
        const hit = withPointerEvents(control, () => withPointerEvents(node, () =>
          hitAt((shared.left + shared.right) / 2, middle(shared),
            (x, y) => document.elementsFromPoint(x, y))));
        const front = hit?.indexOf(node);
        const own = hit?.findIndex(other => control.contains(other));
        if (front === undefined || front < 0 || own < 0) {
          return 'the page could not test whether ' + tag + ' covers the label';
        }
        if (own < front) continue;
        const curved = ['TopLeft', 'TopRight', 'BottomLeft', 'BottomRight'].some(corner =>
          style['border' + corner + 'Radius'].split(' ').some(length => length !== '0px' && length !== '0%'));
        if (paint) return tag + ' draws ' + paint + ' over the label';
        if (curved || !holds(shown, area)) return tag + ' covers part of the label area';
        if (!(color * opacity(style) < 1)) return tag + ' draws an opaque cover over the label';
        if (dimmer) return 'more than one layer dims the label';
        dimmer = node;
        for (let parent = flatParent(node); parent && !parent.contains(control); parent = flatParent(parent)) {
          const style = getComputedStyle(parent);
          if (hasEffects(style) || opacity(style) !== 1) return 'a layer changes the dimming';
        }
      }
      return null;
    }
    const relative = rect => ({
      x: rect.left - bounds.x, y: rect.top - bounds.y,
      width: rect.right - rect.left, height: rect.bottom - rect.top,
    });
    const texts = [];
    const skipped = [];
    for (const label of labels) {
      const area = {...label.column, top: room.top, bottom: room.bottom};
      for (const other of labels) {
        if (other === label || other.ink.left >= area.right || other.ink.right <= area.left) continue;
        if (other.ink.bottom <= label.ink.top) {
          area.top = Math.max(area.top, (other.ink.bottom + label.ink.top) / 2);
        } else if (other.ink.top >= label.ink.bottom) {
          area.bottom = Math.min(area.bottom, (label.ink.bottom + other.ink.top) / 2);
        }
      }
      for (const decoration of decorations) {
        if (!hasRoom(meet(decoration, area))) continue;
        if (decoration.right <= label.ink.left) area.left = Math.max(area.left, decoration.right);
        if (decoration.left >= label.ink.right) area.right = Math.min(area.right, decoration.left);
      }
      const overlap = labels.some(other => other !== label && hasRoom(meet(area, other.ink)))
        || decorations.some(rect => hasRoom(meet(area, rect)));
      const why = overlap ? 'another drawing shares its area'
        : label.cut || !holds(area, label.ink) || !holds(visible(area, control), area)
          ? 'its area is clipped'
          : hasEffects(controlStyle) ? 'the control applies a filter or mask'
          : label.lines.length > 1 ? obstruction(area) : null;
      if (why) {
        if (label.lines.length > 1) skipped.push([label.words, why]);
      } else {
        texts.push({words: label.words, size: label.size, area: relative(area), lines: label.lines.map(relative)});
      }
    }
    return {texts, skipped};
  }
