(() => {
  'use strict';

  const app = document.getElementById('app');
  const searchForm = document.getElementById('global-search-form');
  const searchInput = document.getElementById('global-search-input');
  const statusPill = document.getElementById('server-status');
  const themeBtn = document.getElementById('theme-toggle');
  const toastEl = document.getElementById('toast');

  const state = {
    serverUrl: null,
    sourcesLoaded: false,
    members: [],
    devices: [],
    toastTimer: null,
    routeSeq: 0,
  };

  /* ---------- Theme ---------- */
  const THEMES = ['auto', 'light', 'dark'];
  function applyTheme(theme) {
    if (theme === 'auto') {
      document.documentElement.removeAttribute('data-theme');
    } else {
      document.documentElement.setAttribute('data-theme', theme);
    }
    themeBtn.textContent = theme[0].toUpperCase() + theme.slice(1);
    try { localStorage.setItem('sessiondb.theme', theme); } catch (_) {}
  }
  const savedTheme = (() => {
    try { return localStorage.getItem('sessiondb.theme') || 'auto'; } catch (_) { return 'auto'; }
  })();
  applyTheme(THEMES.includes(savedTheme) ? savedTheme : 'auto');
  themeBtn.addEventListener('click', () => {
    const cur = document.documentElement.getAttribute('data-theme') || 'auto';
    applyTheme(THEMES[(THEMES.indexOf(cur) + 1) % THEMES.length]);
  });

  /* ---------- Helpers ---------- */
  function toast(msg) {
    toastEl.textContent = msg;
    toastEl.classList.add('show');
    clearTimeout(state.toastTimer);
    state.toastTimer = setTimeout(() => toastEl.classList.remove('show'), 2200);
  }

  async function copyText(text, label) {
    try {
      await navigator.clipboard.writeText(text);
      toast(label || 'Copied');
    } catch (_) {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.className = 'copy-fallback';
      document.body.appendChild(ta);
      ta.select();
      try {
        document.execCommand('copy');
        toast(label || 'Copied');
      } catch (__) {
        toast('Copy failed');
      }
      ta.remove();
    }
  }

  function escapeHtml(str) {
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  function el(tag, attrs, ...children) {
    const node = document.createElement(tag);
    if (attrs) {
      for (const [k, v] of Object.entries(attrs)) {
        if (v === null || v === undefined || v === false) continue;
        if (k === 'class') node.className = v;
        else if (k === 'text') node.textContent = v;
        else if (k.startsWith('on') && typeof v === 'function') node.addEventListener(k.slice(2), v);
        else if (v === true) node.setAttribute(k, '');
        else node.setAttribute(k, String(v));
      }
    }
    for (const child of children) {
      if (child === null || child === undefined || child === false) continue;
      if (typeof child === 'string' || typeof child === 'number') {
        node.appendChild(document.createTextNode(String(child)));
      } else if (Array.isArray(child)) {
        for (const c of child) {
          if (c) node.appendChild(typeof c === 'string' ? document.createTextNode(c) : c);
        }
      } else {
        node.appendChild(child);
      }
    }
    return node;
  }

  function formatTime(iso) {
    if (!iso) return '';
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso;
    return d.toLocaleString(undefined, {
      year: 'numeric', month: 'short', day: 'numeric',
      hour: '2-digit', minute: '2-digit',
    });
  }

  function formatRelative(iso) {
    if (!iso) return '';
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return '';
    const sec = Math.round((Date.now() - d.getTime()) / 1000);
    if (sec < 60) return 'just now';
    const min = Math.round(sec / 60);
    if (min < 60) return `${min}m ago`;
    const hr = Math.round(min / 60);
    if (hr < 24) return `${hr}h ago`;
    const day = Math.round(hr / 24);
    if (day < 30) return `${day}d ago`;
    return d.toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
  }

  function formatJson(value) {
    try { return JSON.stringify(value, null, 2); } catch (_) { return String(value); }
  }

  async function apiGet(path) {
    const res = await fetch(path, { headers: { Accept: 'application/json' } });
    const data = await res.json().catch(() => null);
    if (!res.ok) {
      const detail = data?.error?.detail || data?.detail || `HTTP ${res.status}`;
      const err = new Error(detail);
      err.status = res.status;
      throw err;
    }
    return data;
  }

  /* ---------- Safe Markdown Renderer ---------- */
  function rewriteViewerUrl(rawUrl) {
    // Allow historical <upstream>/v1/messages/<uuid> citations inside old transcripts
    // to navigate directly inside the local viewer.
    if (state.serverUrl) {
      const base = state.serverUrl.replace(/\/+$/, '');
      const prefix = `${base}/v1/messages/`;
      if (rawUrl.startsWith(prefix)) {
        const rest = rawUrl.slice(prefix.length).replace(/\/content$/, '');
        if (/^[0-9a-f-]{36}$/i.test(rest)) {
          return { href: `/messages/${rest}`, internal: true };
        }
      }
    }
    if (rawUrl.startsWith(window.location.origin + '/')) {
      return { href: rawUrl.slice(window.location.origin.length), internal: true };
    }
    if (/^\/(messages|sessions)\/[0-9a-f-]{36}(\?leaf=[0-9a-f-]{36})?$/i.test(rawUrl)) {
      return { href: rawUrl, internal: true };
    }
    if (/^(https?:|mailto:)/i.test(rawUrl)) {
      return { href: rawUrl, internal: false };
    }
    return null;
  }

  function renderInlineMarkdown(escaped) {
    const slots = [];
    const stash = (html) => {
      const idx = slots.length;
      slots.push(html);
      return `\u0000SLOT${idx}\u0000`;
    };

    let s = escaped.replace(/`([^`\n]+)`/g, (_, code) => stash(`<code>${code}</code>`));

    // Markdown links [label](url)
    s = s.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (full, label, rawHref) => {
      const unescapedHref = rawHref.replace(/&amp;/g, '&');
      const target = rewriteViewerUrl(unescapedHref);
      if (!target) return full;
      const safeHref = escapeHtml(target.href);
      if (target.internal) {
        return stash(`<a href="${safeHref}" data-nav="${safeHref}">${label}</a>`);
      }
      return stash(`<a href="${safeHref}" target="_blank" rel="noopener noreferrer">${label}</a>`);
    });

    // Bare URLs
    s = s.replace(/(^|[\s(])(https?:\/\/[^\s)<>"']+)/g, (full, lead, rawUrl) => {
      let cleanUrl = rawUrl;
      let trail = '';
      while (/[.,;:!?]$/.test(cleanUrl)) {
        trail = cleanUrl.slice(-1) + trail;
        cleanUrl = cleanUrl.slice(0, -1);
      }
      const unescapedHref = cleanUrl.replace(/&amp;/g, '&');
      const target = rewriteViewerUrl(unescapedHref);
      if (!target) return full;
      const safeHref = escapeHtml(target.href);
      const attrs = target.internal
        ? `href="${safeHref}" data-nav="${safeHref}"`
        : `href="${safeHref}" target="_blank" rel="noopener noreferrer"`;
      return `${lead}${stash(`<a ${attrs}>${cleanUrl}</a>`)}${trail}`;
    });

    s = s.replace(/\*\*([^*\n]+)\*\*/g, '<strong>$1</strong>');
    s = s.replace(/~~([^~\n]+)~~/g, '<del>$1</del>');
    s = s.replace(/(^|[\s(])\*([^*\n]+)\*(?=$|[\s).,;:!?])/g, '$1<em>$2</em>');

    s = s.replace(/\u0000SLOT(\d+)\u0000/g, (_, i) => slots[Number(i)]);
    return s;
  }

  function renderMarkdownNode(text) {
    const container = el('div', { class: 'md' });
    const lines = String(text || '').replace(/\r\n/g, '\n').split('\n');
    const htmlParts = [];
    let i = 0;

    function flushParagraph(buf) {
      if (!buf.length) return;
      const joined = buf.map((l) => renderInlineMarkdown(escapeHtml(l))).join('<br>');
      htmlParts.push(`<p>${joined}</p>`);
      buf.length = 0;
    }

    const para = [];
    while (i < lines.length) {
      const line = lines[i];

      // Fenced code block
      const fence = line.match(/^```([^\s`]*)\s*$/);
      if (fence) {
        flushParagraph(para);
        const lang = fence[1] || '';
        const codeLines = [];
        i++;
        while (i < lines.length && !/^```\s*$/.test(lines[i])) {
          codeLines.push(lines[i]);
          i++;
        }
        if (i < lines.length) i++;
        const rawCode = codeLines.join('\n');
        htmlParts.push(
          `<div class="code-wrap"><div class="code-head"><span>${escapeHtml(lang || 'text')}</span>` +
          `<button type="button" class="msg-action" data-copy-code="1">Copy</button></div>` +
          `<pre><code>${escapeHtml(rawCode)}</code></pre></div>`
        );
        continue;
      }

      // Blank line
      if (/^\s*$/.test(line)) {
        flushParagraph(para);
        i++;
        continue;
      }

      // Horizontal rule
      if (/^\s*(---+|\*\*\*+|___+)\s*$/.test(line)) {
        flushParagraph(para);
        htmlParts.push('<hr>');
        i++;
        continue;
      }

      // Headings
      const heading = line.match(/^(#{1,6})\s+(.*)$/);
      if (heading) {
        flushParagraph(para);
        const lvl = heading[1].length;
        htmlParts.push(`<h${lvl}>${renderInlineMarkdown(escapeHtml(heading[2]))}</h${lvl}>`);
        i++;
        continue;
      }

      // Markdown table
      if (line.includes('|') && i + 1 < lines.length && /^\s*\|?[\s:-]+\|[\s|:-]*$/.test(lines[i + 1])) {
        flushParagraph(para);
        const splitRow = (r) => r.trim().replace(/^\|/, '').replace(/\|$/, '').split('|').map((c) => c.trim());
        const headers = splitRow(line);
        i += 2;
        const rows = [];
        while (i < lines.length && lines[i].includes('|') && !/^\s*$/.test(lines[i])) {
          rows.push(splitRow(lines[i]));
          i++;
        }
        const ths = headers.map((h) => `<th>${renderInlineMarkdown(escapeHtml(h))}</th>`).join('');
        const trs = rows.map((r) => `<tr>${r.map((c) => `<td>${renderInlineMarkdown(escapeHtml(c))}</td>`).join('')}</tr>`).join('');
        htmlParts.push(`<table><thead><tr>${ths}</tr></thead><tbody>${trs}</tbody></table>`);
        continue;
      }

      // Blockquote
      if (/^>\s?/.test(line)) {
        flushParagraph(para);
        const qLines = [];
        while (i < lines.length && /^>\s?/.test(lines[i])) {
          qLines.push(lines[i].replace(/^>\s?/, ''));
          i++;
        }
        htmlParts.push(`<blockquote>${qLines.map((l) => renderInlineMarkdown(escapeHtml(l))).join('<br>')}</blockquote>`);
        continue;
      }

      // Unordered list
      if (/^\s*[-*+]\s+/.test(line)) {
        flushParagraph(para);
        const items = [];
        while (i < lines.length && /^\s*[-*+]\s+/.test(lines[i])) {
          items.push(lines[i].replace(/^\s*[-*+]\s+/, ''));
          i++;
        }
        htmlParts.push(`<ul>${items.map((it) => `<li>${renderInlineMarkdown(escapeHtml(it))}</li>`).join('')}</ul>`);
        continue;
      }

      // Ordered list
      if (/^\s*\d+\.\s+/.test(line)) {
        flushParagraph(para);
        const items = [];
        while (i < lines.length && /^\s*\d+\.\s+/.test(lines[i])) {
          items.push(lines[i].replace(/^\s*\d+\.\s+/, ''));
          i++;
        }
        htmlParts.push(`<ol>${items.map((it) => `<li>${renderInlineMarkdown(escapeHtml(it))}</li>`).join('')}</ol>`);
        continue;
      }

      para.push(line);
      i++;
    }
    flushParagraph(para);

    container.innerHTML = htmlParts.join('');
    container.querySelectorAll('button[data-copy-code]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const code = btn.closest('.code-wrap')?.querySelector('pre code')?.textContent || '';
        copyText(code, 'Copied code');
      });
    });
    return container;
  }

  /* ---------- Unwrap native user prompt envelopes ---------- */
  function unwrapUserText(text) {
    const trimmed = String(text || '').trim();
    const userReq = trimmed.match(/^<USER_REQUEST>\s*([\s\S]*?)\s*<\/USER_REQUEST>([\s\S]*)$/);
    if (userReq) {
      return { body: userReq[1].trim(), extra: userReq[2].trim() };
    }
    const msgTag = trimmed.match(/^<message\b[^>]*>\s*([\s\S]*?)\s*<\/message>$/);
    if (msgTag) {
      return { body: msgTag[1].trim(), extra: '' };
    }
    return { body: trimmed, extra: '' };
  }

  /* ---------- Status & sources ---------- */
  async function loadStatus() {
    try {
      const data = await apiGet('/api/status');
      state.serverUrl = data.server;
      let hostLabel = data.server;
      try {
        const u = new URL(data.server);
        hostLabel = u.host;
      } catch (_) {}
      statusPill.className = 'status-pill ok';
      statusPill.title = `Connected to ${data.server} (server ${data.info.server_version})`;
      statusPill.querySelector('.status-label').textContent = hostLabel;
    } catch (err) {
      statusPill.className = 'status-pill err';
      statusPill.title = err.message;
      statusPill.querySelector('.status-label').textContent = 'Server offline';
    }
  }

  async function ensureSources() {
    if (state.sourcesLoaded) return;
    try {
      const page = await apiGet('/api/sources');
      const members = new Set();
      const devices = new Set();
      for (const s of page.data || []) {
        if (s.member) members.add(s.member);
        if (s.device_label) devices.add(s.device_label);
      }
      state.members = [...members].sort();
      state.devices = [...devices].sort();
      state.sourcesLoaded = true;
    } catch (_) {}
  }

  function harnessBadge(harness) {
    return el('span', { class: `badge badge-harness-${harness}`, text: harness });
  }

  /* ---------- Content Block Rendering ---------- */
  function renderToolOutputBlock(b) {
    if (b.type === 'text') {
      return el('pre', { text: b.text || '' });
    }
    if (b.type === 'json') {
      return el('pre', { text: formatJson(b.value) });
    }
    if (b.type === 'artifact') {
      return renderArtifactBlock(b);
    }
    return el('pre', { text: formatJson(b) });
  }

  function renderArtifactBlock(b) {
    const url = `/api/artifacts/${b.artifact_id}/content`;
    const isRasterImage = ['image/png', 'image/jpeg', 'image/gif', 'image/webp'].includes(b.media_type);
    if (isRasterImage) {
      return el('div', {},
        el('a', { href: url, target: '_blank', rel: 'noopener noreferrer' },
          el('img', { class: 'artifact-img', src: url, alt: b.alt || b.media_type, loading: 'lazy' })
        )
      );
    }
    return el('div', {},
      el('a', { class: 'btn', href: url }, `Download artifact (${b.media_type})`)
    );
  }

  function renderBlock(block, isUserNative) {
    if (block.type === 'content_reference') {
      return el('div', { class: 'badge badge-warn' }, `[${block.original_type || 'block'} #${block.block_index} truncated]`);
    }
    if (block.type === 'text') {
      if (isUserNative) {
        const { body, extra } = unwrapUserText(block.text);
        const nodes = [renderMarkdownNode(body)];
        if (extra) {
          nodes.push(
            el('details', { class: 'block' },
              el('summary', {}, el('span', { text: 'Attached prompt metadata' })),
              el('div', { class: 'block-content' }, el('pre', { text: extra }))
            )
          );
        }
        return el('div', {}, ...nodes);
      }
      return renderMarkdownNode(block.text || '');
    }
    if (block.type === 'reasoning') {
      return el('details', { class: 'block block-reasoning', 'data-block-kind': 'reasoning' },
        el('summary', {},
          el('span', { class: 'badge', text: block.redacted ? 'Reasoning (redacted)' : 'Reasoning' }),
          el('span', { text: `${(block.text || '').length.toLocaleString()} chars` })
        ),
        el('div', { class: 'block-content' }, renderMarkdownNode(block.text || '(redacted)'))
      );
    }
    if (block.type === 'tool_call') {
      const inputText = block.input?.encoding === 'json'
        ? formatJson(block.input.value)
        : (block.input?.value ?? '');
      return el('details', { class: 'block block-tool', 'data-block-kind': 'tool' },
        el('summary', {},
          el('span', { class: 'badge', text: 'Tool call' }),
          el('span', { class: 'mono', text: block.name || 'tool' }),
          block.call_id ? el('span', { class: 'mono', text: block.call_id.slice(0, 14) }) : null
        ),
        el('div', { class: 'block-content' }, el('pre', { text: inputText }))
      );
    }
    if (block.type === 'tool_result') {
      const statusClass = block.status === 'error' ? 'badge-err' : block.status === 'success' ? 'badge-ok' : '';
      const outputs = (block.content || []).map(renderToolOutputBlock);
      return el('details', { class: 'block block-tool', 'data-block-kind': 'tool' },
        el('summary', {},
          el('span', { class: `badge ${statusClass}`, text: `Tool result (${block.status || 'unknown'})` }),
          block.call_id ? el('span', { class: 'mono', text: block.call_id.slice(0, 14) }) : null
        ),
        el('div', { class: 'block-content' }, ...(outputs.length ? outputs : [el('pre', { text: '(empty output)' })]))
      );
    }
    if (block.type === 'artifact') {
      return renderArtifactBlock(block);
    }
    if (block.type === 'json') {
      return el('details', { class: 'block', 'data-block-kind': 'tool' },
        el('summary', {}, el('span', { class: 'badge', text: 'JSON block' })),
        el('div', { class: 'block-content' }, el('pre', { text: formatJson(block.value) }))
      );
    }
    return el('details', { class: 'block', 'data-block-kind': 'tool' },
      el('summary', {}, el('span', { class: 'badge', text: block.type || 'Block' })),
      el('div', { class: 'block-content' }, el('pre', { text: formatJson(block) }))
    );
  }

  function renderMessageCard(msg, opts) {
    const isAnchor = opts.anchorId && msg.id === opts.anchorId;
    const isHarness = msg.origin === 'harness' || msg.role === 'system';
    const isUserNative = msg.role === 'user' && msg.origin !== 'harness';
    const isToolOnly = msg.role === 'tool' || (
      msg.content.length > 0 && msg.content.every((b) =>
        b.type === 'tool_call' || b.type === 'tool_result' ||
        (b.type === 'content_reference' && (b.original_type === 'tool_call' || b.original_type === 'tool_result'))
      )
    );

    const permalink = `/messages/${msg.id}`;
    const fullUrl = `${window.location.origin}${permalink}`;

    const classes = ['msg'];
    if (isUserNative) classes.push('msg-user');
    if (isHarness) classes.push('msg-harness');
    if (isToolOnly && !isUserNative && !isHarness) classes.push('msg-tool-only');
    if (isAnchor) classes.push('msg-anchor');

    const bodyNode = el('div', { class: 'msg-body' });

    function populateBody(blocks, truncated) {
      bodyNode.innerHTML = '';
      if (!blocks || !blocks.length) {
        bodyNode.appendChild(el('span', { class: 'section-meta', text: '(empty message)' }));
      } else {
        for (const b of blocks) {
          bodyNode.appendChild(renderBlock(b, isUserNative));
        }
      }
      if (truncated) {
        const expandBtn = el('button', {
          type: 'button',
          class: 'btn',
          text: 'Load full content',
          onclick: async () => {
            expandBtn.disabled = true;
            expandBtn.textContent = 'Loading…';
            try {
              const full = await apiGet(`/api/messages/${msg.id}/content`);
              populateBody(full.content || [], false);
              toast('Loaded full message content');
            } catch (err) {
              expandBtn.disabled = false;
              expandBtn.textContent = 'Retry load full content';
              toast(`Error: ${err.message}`);
            }
          },
        });
        bodyNode.appendChild(
          el('div', { class: 'truncated-bar' },
            el('span', { text: 'Message preview shortened (>64 KiB).' }),
            expandBtn
          )
        );
      }
    }

    populateBody(msg.content || [], Boolean(msg.truncated));

    const head = el('div', { class: 'msg-head' },
      el('div', { class: 'msg-head-left' },
        el('span', { class: 'msg-role', text: msg.role }),
        msg.origin && msg.origin !== 'model' && msg.origin !== 'native_user'
          ? el('span', { class: 'badge', text: msg.origin })
          : null,
        msg.model ? el('span', { class: 'mono', text: msg.model }) : null,
        isAnchor ? el('span', { class: 'badge badge-accent', text: 'Cited message' }) : null
      ),
      el('div', { class: 'msg-head-right' },
        el('span', { title: msg.timestamp || '' }, formatTime(msg.timestamp)),
        el('a', { class: 'msg-action mono', href: permalink, 'data-nav': permalink, title: 'Direct link to this message' }, `#${msg.sequence}`),
        el('button', {
          type: 'button',
          class: 'msg-action',
          text: 'Copy link',
          onclick: () => copyText(fullUrl, 'Copied message link'),
        }),
        el('button', {
          type: 'button',
          class: 'msg-action',
          text: 'CLI',
          title: `sessiondb messages show ${msg.id} -C 2`,
          onclick: () => copyText(`sessiondb messages show ${msg.id} -C 2`, 'Copied CLI command'),
        })
      )
    );

    if (isHarness && !isAnchor) {
      return el('article', { class: classes.join(' '), id: `msg-${msg.id}`, 'data-msg-kind': 'harness' },
        el('details', { 'data-harness-details': '1' },
          el('summary', {},
            el('span', {},
              el('span', { class: 'badge', text: msg.origin === 'harness' ? 'Harness instruction' : 'System' }),
              ' ',
              el('span', { class: 'mono', text: `#${msg.sequence}` }),
              msg.timestamp ? ` · ${formatTime(msg.timestamp)}` : ''
            ),
            el('span', { class: 'section-meta', text: 'Click to expand' })
          ),
          head,
          bodyNode
        )
      );
    }

    return el('article', { class: classes.join(' '), id: `msg-${msg.id}` }, head, bodyNode);
  }

  /* ---------- Views ---------- */
  async function renderHome(url, seq) {
    document.title = 'SessionDB';
    await ensureSources();
    if (seq !== state.routeSeq) return;

    const params = url.searchParams;
    const q = params.get('q') || '';
    const mode = params.get('mode') || 'keyword';
    const sort = params.get('sort') || 'relevance';
    const harness = params.get('harness') || '';
    const member = params.get('member') || '';
    const device = params.get('device') || '';
    const includeTools = params.get('include_tools') === '1';

    searchInput.value = q;

    const modeSel = el('select', { 'aria-label': 'Search mode' },
      el('option', { value: 'keyword', selected: mode === 'keyword', text: 'Keyword' }),
      el('option', { value: 'hybrid', selected: mode === 'hybrid', text: 'Hybrid' }),
      el('option', { value: 'semantic', selected: mode === 'semantic', text: 'Semantic' })
    );
    const sortSel = el('select', { 'aria-label': 'Sort order' },
      el('option', { value: 'relevance', selected: sort === 'relevance', text: 'Relevance' }),
      el('option', { value: 'newest', selected: sort === 'newest', text: 'Newest' })
    );
    const harnessSel = el('select', { 'aria-label': 'Harness' },
      el('option', { value: '', selected: harness === '', text: 'All harnesses' }),
      ...['antigravity', 'codex', 'claude', 'pi'].map((h) =>
        el('option', { value: h, selected: harness === h, text: h })
      )
    );
    const memberSel = el('select', { 'aria-label': 'Member' },
      el('option', { value: '', selected: member === '', text: 'All members' }),
      ...state.members.map((m) => el('option', { value: m, selected: member === m, text: m }))
    );
    const deviceSel = el('select', { 'aria-label': 'Device' },
      el('option', { value: '', selected: device === '', text: 'All devices' }),
      ...state.devices.map((d) => el('option', { value: d, selected: device === d, text: d }))
    );
    const toolsCheck = el('input', { type: 'checkbox', checked: includeTools });

    function pushFilters() {
      const next = new URLSearchParams();
      const query = searchInput.value.trim();
      if (query) next.set('q', query);
      if (modeSel.value !== 'keyword') next.set('mode', modeSel.value);
      if (sortSel.value !== 'relevance') next.set('sort', sortSel.value);
      if (harnessSel.value) next.set('harness', harnessSel.value);
      if (memberSel.value) next.set('member', memberSel.value);
      if (deviceSel.value) next.set('device', deviceSel.value);
      if (toolsCheck.checked) next.set('include_tools', '1');
      const qs = next.toString();
      navigate(qs ? `/?${qs}` : '/');
    }

    for (const ctrl of [modeSel, sortSel, harnessSel, memberSel, deviceSel, toolsCheck]) {
      ctrl.addEventListener('change', pushFilters);
    }

    const filterBar = el('div', { class: 'filters' },
      q ? modeSel : null,
      q ? sortSel : null,
      harnessSel,
      state.members.length ? memberSel : null,
      state.devices.length ? deviceSel : null,
      q ? el('label', { class: 'check' }, toolsCheck, 'Include tools') : null,
      q ? el('button', { type: 'button', class: 'btn', text: 'Clear search', onclick: () => navigate('/') }) : null
    );

    const resultsArea = el('div', {}, el('div', { class: 'notice', text: q ? 'Searching…' : 'Loading sessions…' }));
    app.innerHTML = '';
    app.appendChild(filterBar);
    app.appendChild(resultsArea);

    if (q) {
      document.title = `${q} — SessionDB`;
      await loadSearchResults(resultsArea, { q, mode, sort, harness, member, device, includeTools }, seq);
    } else {
      await loadSessionsList(resultsArea, { harness, member, device }, seq);
    }
  }

  async function loadSearchResults(container, filters, seq) {
    const list = el('div', { class: 'card-list' });
    const headerMeta = el('span', { class: 'section-meta' });
    const moreWrap = el('div', { class: 'load-more' });
    let nextCursor = null;

    async function fetchPage(append) {
      const qs = new URLSearchParams({
        q: filters.q,
        mode: filters.mode,
        sort: filters.sort,
        limit: '20',
      });
      if (filters.harness) qs.set('harness', filters.harness);
      if (filters.member) qs.set('member', filters.member);
      if (filters.device) qs.set('device_label', filters.device);
      if (filters.includeTools) qs.set('include_tools', 'true');
      if (append && nextCursor) qs.set('cursor', nextCursor);

      const page = await apiGet(`/api/search?${qs.toString()}`);
      if (seq !== state.routeSeq) return;
      nextCursor = page.next_cursor || null;
      const cov = page.coverage;
      if (cov) {
        headerMeta.textContent = `${cov.keyword_ready_messages.toLocaleString()} indexed messages (${page.mode})`;
      }
      if (!append) {
        container.innerHTML = '';
        container.appendChild(
          el('div', { class: 'section-bar' },
            el('h2', { class: 'section-title', text: 'Search results' }),
            headerMeta
          )
        );
        if (!page.data.length) {
          container.appendChild(el('div', { class: 'notice', text: `No matches found for "${filters.q}".` }));
          return;
        }
        container.appendChild(list);
        container.appendChild(moreWrap);
      }

      for (const hit of page.data) {
        const href = hit.leaf_id && hit.leaf_id !== hit.message_id
          ? `/messages/${hit.message_id}?leaf=${hit.leaf_id}`
          : `/messages/${hit.message_id}`;
        list.appendChild(
          el('a', { class: 'card', href, 'data-nav': href },
            el('div', { class: 'card-title', text: hit.title || 'Untitled session' }),
            el('div', { class: 'card-meta' },
              harnessBadge(hit.harness),
              el('span', { class: 'badge', text: hit.role }),
              hit.tool_name ? el('span', { class: 'badge mono', text: hit.tool_name }) : null,
              el('span', { text: `${hit.member || 'unattributed'} @ ${hit.device_label || 'unknown'}` }),
              hit.timestamp ? el('span', { title: hit.timestamp, text: formatTime(hit.timestamp) }) : null,
              hit.recorded_cwd ? el('span', { class: 'mono', text: hit.recorded_cwd }) : null
            ),
            el('div', { class: 'card-excerpt', text: hit.excerpt || '' })
          )
        );
      }

      moreWrap.innerHTML = '';
      if (nextCursor) {
        const btn = el('button', {
          type: 'button',
          class: 'btn',
          text: 'Load more results',
          onclick: async () => {
            btn.disabled = true;
            btn.textContent = 'Loading…';
            try { await fetchPage(true); } catch (err) { toast(err.message); btn.disabled = false; btn.textContent = 'Load more results'; }
          },
        });
        moreWrap.appendChild(btn);
      }
    }

    try {
      await fetchPage(false);
    } catch (err) {
      if (seq !== state.routeSeq) return;
      container.innerHTML = '';
      container.appendChild(el('div', { class: 'notice notice-err', text: `Search failed: ${err.message}` }));
    }
  }

  async function loadSessionsList(container, filters, seq) {
    const list = el('div', { class: 'card-list' });
    const moreWrap = el('div', { class: 'load-more' });
    let nextCursor = null;

    async function fetchPage(append) {
      const qs = new URLSearchParams({ limit: '40' });
      if (filters.harness) qs.set('harness', filters.harness);
      if (filters.member) qs.set('member', filters.member);
      if (filters.device) qs.set('device_label', filters.device);
      if (append && nextCursor) qs.set('cursor', nextCursor);

      const page = await apiGet(`/api/sessions?${qs.toString()}`);
      if (seq !== state.routeSeq) return;
      nextCursor = page.next_cursor || null;
      if (!append) {
        container.innerHTML = '';
        container.appendChild(
          el('div', { class: 'section-bar' },
            el('h2', { class: 'section-title', text: 'Recent sessions' }),
            el('span', { class: 'section-meta', text: 'Click any session to read its thread' })
          )
        );
        if (!page.data.length) {
          container.appendChild(el('div', { class: 'notice', text: 'No sessions match these filters.' }));
          return;
        }
        container.appendChild(list);
        container.appendChild(moreWrap);
      }

      for (const s of page.data) {
        const href = `/sessions/${s.id}`;
        list.appendChild(
          el('a', { class: 'card', href, 'data-nav': href },
            el('div', { class: 'card-title', text: s.title || 'Untitled session' }),
            el('div', { class: 'card-meta' },
              harnessBadge(s.harness),
              el('span', { text: `${s.member || 'unattributed'} @ ${s.device_label || 'unknown'}` }),
              el('span', { text: `${s.message_count.toLocaleString()} messages` }),
              el('span', { title: s.updated_at, text: formatRelative(s.updated_at) }),
              s.recorded_cwd ? el('span', { class: 'mono', text: s.recorded_cwd }) : null
            )
          )
        );
      }

      moreWrap.innerHTML = '';
      if (nextCursor) {
        const btn = el('button', {
          type: 'button',
          class: 'btn',
          text: 'Load more sessions',
          onclick: async () => {
            btn.disabled = true;
            btn.textContent = 'Loading…';
            try { await fetchPage(true); } catch (err) { toast(err.message); btn.disabled = false; btn.textContent = 'Load more sessions'; }
          },
        });
        moreWrap.appendChild(btn);
      }
    }

    try {
      await fetchPage(false);
    } catch (err) {
      if (seq !== state.routeSeq) return;
      container.innerHTML = '';
      container.appendChild(el('div', { class: 'notice notice-err', text: `Could not load sessions: ${err.message}` }));
    }
  }

  /* ---------- Session & Message Reader ---------- */
  async function renderThread(opts, seq) {
    app.innerHTML = '';
    app.appendChild(el('div', { class: 'notice', text: 'Loading conversation…' }));

    let session = null;
    let anchorId = opts.messageId || null;
    let anchorFull = null;
    let branchChoices = [];
    let aroundFallback = null;
    const leafParam = opts.leafId || null;
    const branchOnly = opts.branchOnly || false;

    try {
      if (opts.messageId) {
        const qs = leafParam ? `?leaf=${encodeURIComponent(leafParam)}` : '';
        const view = await apiGet(`/api/messages/${opts.messageId}/view${qs}`);
        if (seq !== state.routeSeq) return;
        session = view.session;
        anchorFull = view.anchor_full;
        branchChoices = view.branch_choices || [];
        aroundFallback = view.around_fallback;
      } else {
        session = await apiGet(`/api/sessions/${opts.sessionId}`);
        if (seq !== state.routeSeq) return;
      }
    } catch (err) {
      if (seq !== state.routeSeq) return;
      app.innerHTML = '';
      app.appendChild(
        el('div', { class: 'notice notice-err' },
          el('div', { text: `Could not load ${opts.messageId ? 'message' : 'session'}: ${err.message}` }),
          el('div', { class: 'mt-12' },
            el('a', { class: 'btn', href: '/', 'data-nav': '/', text: '← Back to sessions' })
          )
        )
      );
      return;
    }

    document.title = `${session.title || 'Session'} — SessionDB`;

    // Fetch messages along the session (or specific branch if requested).
    const messages = [];
    let nextCursor = null;
    let foundAnchor = !anchorId;
    let usedAroundFallback = false;

    try {
      const maxPages = anchorId ? 12 : 2;
      for (let pageIdx = 0; pageIdx < maxPages; pageIdx++) {
        const qs = new URLSearchParams({ limit: '200' });
        if (nextCursor) qs.set('cursor', nextCursor);
        if (branchOnly && leafParam) qs.set('leaf_id', leafParam);
        const page = await apiGet(`/api/sessions/${session.id}/messages?${qs.toString()}`);
        if (seq !== state.routeSeq) return;
        for (const m of page.data || []) {
          if (anchorId && m.id === anchorId) {
            foundAnchor = true;
            if (anchorFull && Array.isArray(anchorFull.content)) {
              m.content = anchorFull.content;
              m.truncated = false;
            }
          }
          messages.push(m);
        }
        nextCursor = page.next_cursor || null;
        if (!nextCursor || (foundAnchor && pageIdx >= 0 && !anchorId) || (foundAnchor && messages.length >= 200)) {
          break;
        }
      }
    } catch (err) {
      if (seq !== state.routeSeq) return;
      if (!aroundFallback) {
        app.innerHTML = '';
        app.appendChild(el('div', { class: 'notice notice-err', text: `Failed to load messages: ${err.message}` }));
        return;
      }
    }

    // If a gigantic session didn't reach the anchor within 12 pages, display the centered around-context.
    if (anchorId && !foundAnchor && aroundFallback && aroundFallback.data?.length) {
      messages.length = 0;
      nextCursor = null;
      usedAroundFallback = true;
      for (const m of aroundFallback.data) {
        if (m.id === anchorId && anchorFull && Array.isArray(anchorFull.content)) {
          m.content = anchorFull.content;
          m.truncated = false;
        }
        messages.push(m);
      }
    }

    renderThreadDom({
      session,
      messages,
      nextCursor,
      anchorId,
      leafParam,
      branchOnly,
      branchChoices,
      usedAroundFallback,
    }, seq);
  }

  function renderThreadDom(ctx, seq) {
    const { session, messages, anchorId, leafParam, branchOnly, branchChoices, usedAroundFallback } = ctx;
    let nextCursor = ctx.nextCursor;

    const messagesContainer = el('div', { class: 'messages' });
    let toolsExpanded = false;
    let reasoningExpanded = false;
    let harnessExpanded = false;

    function syncBlockToggles() {
      messagesContainer.querySelectorAll('details[data-block-kind="tool"]').forEach((d) => { d.open = toolsExpanded; });
      messagesContainer.querySelectorAll('details[data-block-kind="reasoning"]').forEach((d) => { d.open = reasoningExpanded; });
      messagesContainer.querySelectorAll('details[data-harness-details="1"]').forEach((d) => { d.open = harnessExpanded; });
    }

    const toggleToolsBtn = el('button', {
      type: 'button',
      class: 'btn',
      text: 'Expand tools',
      onclick: () => {
        toolsExpanded = !toolsExpanded;
        toggleToolsBtn.classList.toggle('btn-active', toolsExpanded);
        toggleToolsBtn.textContent = toolsExpanded ? 'Collapse tools' : 'Expand tools';
        syncBlockToggles();
      },
    });
    const toggleReasoningBtn = el('button', {
      type: 'button',
      class: 'btn',
      text: 'Expand reasoning',
      onclick: () => {
        reasoningExpanded = !reasoningExpanded;
        toggleReasoningBtn.classList.toggle('btn-active', reasoningExpanded);
        toggleReasoningBtn.textContent = reasoningExpanded ? 'Collapse reasoning' : 'Expand reasoning';
        syncBlockToggles();
      },
    });
    const toggleHarnessBtn = el('button', {
      type: 'button',
      class: 'btn',
      text: 'Show system/harness',
      onclick: () => {
        harnessExpanded = !harnessExpanded;
        toggleHarnessBtn.classList.toggle('btn-active', harnessExpanded);
        toggleHarnessBtn.textContent = harnessExpanded ? 'Collapse system/harness' : 'Show system/harness';
        syncBlockToggles();
      },
    });

    const relations = (session.relations || []).filter((r) => r.session_id);
    const relationsRow = relations.length
      ? el('div', { class: 'session-relations' },
          el('span', { text: 'Related sessions:' }),
          ...relations.map((r) => {
            const href = `/sessions/${r.session_id}`;
            return el('a', { class: 'badge badge-accent', href, 'data-nav': href }, `${r.relation_type} · ${r.session_id.slice(0, 8)}`);
          })
        )
      : null;

    const currentFullUrl = window.location.href;
    const cliCmd = anchorId
      ? `sessiondb messages show ${anchorId} -C 2`
      : `sessiondb sessions show ${session.id}`;

    const header = el('section', { class: 'session-header' },
      el('div', { class: 'session-nav' },
        el('a', { href: '/', 'data-nav': '/', text: '← All sessions' }),
        el('div', { class: 'msg-head-right' },
          el('button', { type: 'button', class: 'btn', text: 'Copy link', onclick: () => copyText(currentFullUrl, 'Copied link') }),
          el('button', { type: 'button', class: 'btn', text: 'Copy CLI', title: cliCmd, onclick: () => copyText(cliCmd, 'Copied CLI command') })
        )
      ),
      el('h1', { class: 'session-title', text: session.title || 'Untitled session' }),
      el('div', { class: 'session-meta-grid' },
        harnessBadge(session.harness),
        el('span', { text: `${session.member || 'unattributed'} @ ${session.device_label || 'unknown'}` }),
        el('span', { text: `${session.message_count.toLocaleString()} messages` }),
        session.started_at ? el('span', { title: session.started_at, text: `Started ${formatTime(session.started_at)}` }) : null,
        session.recorded_cwd ? el('span', { class: 'mono', text: session.recorded_cwd }) : null,
        el('span', { class: 'mono', title: 'Native session ID', text: session.native_session_id })
      ),
      relationsRow,
      el('div', { class: 'session-toolbar' },
        anchorId ? el('button', {
          type: 'button',
          class: 'btn btn-primary',
          text: 'Jump to cited message',
          onclick: () => {
            const target = document.getElementById(`msg-${anchorId}`);
            if (target) target.scrollIntoView({ behavior: 'smooth', block: 'center' });
          },
        }) : null,
        toggleToolsBtn,
        toggleReasoningBtn,
        toggleHarnessBtn
      )
    );

    const banners = [];
    if (usedAroundFallback) {
      const fullHref = `/sessions/${session.id}`;
      banners.push(
        el('div', { class: 'branch-bar' },
          el('span', { text: 'Large session: showing 50 messages around the cited message.' }),
          el('a', { class: 'btn', href: fullHref, 'data-nav': fullHref, text: 'Open from start' })
        )
      );
    }
    if (branchChoices.length || leafParam) {
      const items = [el('span', { text: branchOnly ? 'Viewing selected branch.' : 'Branched conversation:' })];
      if (anchorId && leafParam) {
        const toggleHref = branchOnly
          ? `/messages/${anchorId}?leaf=${leafParam}`
          : `/messages/${anchorId}?leaf=${leafParam}&branch=1`;
        items.push(el('a', {
          class: 'btn',
          href: toggleHref,
          'data-nav': toggleHref,
          text: branchOnly ? 'Show full session' : 'Isolate cited branch',
        }));
      }
      for (const child of branchChoices) {
        const href = `/messages/${anchorId || child}?leaf=${child}&branch=1`;
        items.push(el('a', { class: 'btn mono', href, 'data-nav': href, text: `Branch ${child.slice(0, 8)}` }));
      }
      banners.push(el('div', { class: 'branch-bar' }, ...items));
    }

    for (const msg of messages) {
      messagesContainer.appendChild(renderMessageCard(msg, { anchorId }));
    }

    const moreWrap = el('div', { class: 'load-more' });
    function renderMoreBtn() {
      moreWrap.innerHTML = '';
      if (!nextCursor) return;
      const btn = el('button', {
        type: 'button',
        class: 'btn',
        text: `Load more messages (${messages.length} loaded of ${session.message_count})`,
        onclick: async () => {
          btn.disabled = true;
          btn.textContent = 'Loading…';
          try {
            const qs = new URLSearchParams({ limit: '200', cursor: nextCursor });
            if (branchOnly && leafParam) qs.set('leaf_id', leafParam);
            const page = await apiGet(`/api/sessions/${session.id}/messages?${qs.toString()}`);
            if (seq !== state.routeSeq) return;
            for (const m of page.data || []) {
              messages.push(m);
              messagesContainer.appendChild(renderMessageCard(m, { anchorId }));
            }
            nextCursor = page.next_cursor || null;
            syncBlockToggles();
            renderMoreBtn();
          } catch (err) {
            toast(err.message);
            btn.disabled = false;
            btn.textContent = 'Retry load more';
          }
        },
      });
      moreWrap.appendChild(btn);
    }
    renderMoreBtn();

    app.innerHTML = '';
    app.appendChild(header);
    for (const b of banners) app.appendChild(b);
    app.appendChild(messagesContainer);
    app.appendChild(moreWrap);

    if (anchorId) {
      requestAnimationFrame(() => {
        const target = document.getElementById(`msg-${anchorId}`);
        if (target) target.scrollIntoView({ behavior: 'smooth', block: 'center' });
      });
    }
  }

  /* ---------- Router ---------- */
  function navigate(path) {
    if (path === window.location.pathname + window.location.search) return;
    window.history.pushState({}, '', path);
    route();
  }

  function route() {
    const seq = ++state.routeSeq;
    const url = new URL(window.location.href);
    const path = url.pathname;

    const msgMatch = path.match(/^\/messages\/([0-9a-f-]{36})\/?$/i);
    if (msgMatch) {
      renderThread({
        messageId: msgMatch[1],
        leafId: url.searchParams.get('leaf') || null,
        branchOnly: url.searchParams.get('branch') === '1',
      }, seq);
      return;
    }

    const sessMatch = path.match(/^\/sessions\/([0-9a-f-]{36})\/?$/i);
    if (sessMatch) {
      renderThread({
        sessionId: sessMatch[1],
        leafId: url.searchParams.get('leaf') || null,
        branchOnly: url.searchParams.get('branch') === '1',
      }, seq);
      return;
    }

    renderHome(url, seq);
  }

  /* ---------- Global events ---------- */
  searchForm.addEventListener('submit', (e) => {
    e.preventDefault();
    const q = searchInput.value.trim();
    const current = new URL(window.location.href);
    const next = new URLSearchParams();
    if (q) next.set('q', q);
    if (current.pathname === '/') {
      for (const k of ['mode', 'sort', 'harness', 'member', 'device', 'include_tools']) {
        const v = current.searchParams.get(k);
        if (v) next.set(k, v);
      }
    }
    const qs = next.toString();
    navigate(qs ? `/?${qs}` : '/');
  });

  document.addEventListener('click', (e) => {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const link = e.target.closest('a[data-nav]');
    if (!link) return;
    e.preventDefault();
    navigate(link.getAttribute('data-nav'));
  });

  document.addEventListener('keydown', (e) => {
    if (e.key === '/' && !e.metaKey && !e.ctrlKey && !e.altKey) {
      const tag = document.activeElement?.tagName;
      if (tag !== 'INPUT' && tag !== 'TEXTAREA' && tag !== 'SELECT') {
        e.preventDefault();
        searchInput.focus();
        searchInput.select();
      }
    } else if (e.key === 'Escape' && document.activeElement === searchInput) {
      searchInput.blur();
    }
  });

  window.addEventListener('popstate', route);

  loadStatus();
  route();
})();
