(() => {
  'use strict';

  const shell = document.getElementById('shell');
  const sidebarBackdrop = document.getElementById('sidebar-backdrop');
  const sidebarCollapseBtn = document.getElementById('sidebar-collapse-btn');
  const sidebarExpandBtn = document.getElementById('sidebar-expand-btn');
  const sidebarSessionsEl = document.getElementById('sidebar-sessions');
  const sidebarFiltersToggle = document.getElementById('sidebar-filters-toggle');
  const sidebarFiltersEl = document.getElementById('sidebar-filters');
  const sidebarFilterDot = document.getElementById('sidebar-filter-dot');
  const filterHarnessSel = document.getElementById('filter-harness');
  const filterMemberSel = document.getElementById('filter-member');
  const filterDeviceSel = document.getElementById('filter-device');
  const filterResetBtn = document.getElementById('filter-reset-btn');
  const navHome = document.getElementById('nav-home');
  const navDocs = document.getElementById('nav-docs');
  const statusEl = document.getElementById('server-status');
  const themeBtn = document.getElementById('theme-toggle');
  const topbar = document.getElementById('topbar');
  const topbarTitleWrap = document.getElementById('topbar-title-wrap');
  const topbarRight = document.getElementById('topbar-right');
  const canvas = document.getElementById('canvas');
  const app = document.getElementById('app');
  const scrollBottomBtn = document.getElementById('scroll-bottom-btn');
  const popoverEl = document.getElementById('popover');
  const toastEl = document.getElementById('toast');

  const state = {
    serverUrl: null,
    sourcesLoaded: false,
    members: [],
    devices: [],
    sidebarSessions: [],
    sidebarCursor: null,
    sidebarPromise: null,
    sidebarFilters: { harness: '', member: '', device: '' },
    activeSessionId: null,
    activeRoute: 'home',
    toastTimer: null,
    routeSeq: 0,
    popoverAnchor: null,
    viewPrefs: {
      expandActivity: false,
      expandThoughts: false,
      showHarness: false,
    },
  };

  /* ---------- Inline SVG Icons ---------- */
  const ICONS = {
    chevron: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 18 15 12 9 6"/></svg>',
    terminal: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>',
    file: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/></svg>',
    edit: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/></svg>',
    search: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>',
    thought: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3a7 7 0 0 0-4 12.75V18a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1v-2.25A7 7 0 0 0 12 3z"/><line x1="9" y1="22" x2="15" y2="22"/></svg>',
    tool: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"/></svg>',
    sparkle: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none"><path d="M12 2L14.8 9.2L22 12L14.8 14.8L12 22L9.2 14.8L2 12L9.2 9.2L12 2Z" fill="currentColor"/></svg>',
    check: '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg>',
    x: '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>',
    circle: '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="8"/></svg>',
    dot: '<svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><circle cx="12" cy="12" r="5"/></svg>',
    copy: '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
    link: '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/></svg>',
    more: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/></svg>',
    arrowUp: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="19" x2="12" y2="5"/><polyline points="5 12 12 5 19 12"/></svg>',
    sun: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><circle cx="12" cy="12" r="4"/><line x1="12" y1="2" x2="12" y2="4"/><line x1="12" y1="20" x2="12" y2="22"/><line x1="4.93" y1="4.93" x2="6.34" y2="6.34"/><line x1="17.66" y1="17.66" x2="19.07" y2="19.07"/><line x1="2" y1="12" x2="4" y2="12"/><line x1="20" y1="12" x2="22" y2="12"/><line x1="4.93" y1="19.07" x2="6.34" y2="17.66"/><line x1="17.66" y1="6.34" x2="19.07" y2="4.93"/></svg>',
    moon: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>',
    contrast: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9"><circle cx="12" cy="12" r="9"/><path d="M12 3a9 9 0 0 1 0 18z" fill="currentColor"/></svg>',
    checklist: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M9 11l3 3L22 4"/><path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"/></svg>',
    bell: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9"/><path d="M13.73 21a2 2 0 0 1-3.46 0"/></svg>',
  };

  function svgSpan(cls, iconName) {
    const span = document.createElement('span');
    span.className = cls;
    span.setAttribute('aria-hidden', 'true');
    span.innerHTML = ICONS[iconName] || '';
    return span;
  }

  /* ---------- Theme (Dark / Light / Auto) ---------- */
  const THEMES = ['dark', 'light', 'auto'];
  function applyTheme(theme) {
    if (theme === 'auto') {
      document.documentElement.removeAttribute('data-theme');
      themeBtn.innerHTML = ICONS.contrast;
      themeBtn.title = 'Theme: Auto (click for Dark)';
    } else if (theme === 'light') {
      document.documentElement.setAttribute('data-theme', 'light');
      themeBtn.innerHTML = ICONS.sun;
      themeBtn.title = 'Theme: Light (click for Auto)';
    } else {
      document.documentElement.setAttribute('data-theme', 'dark');
      themeBtn.innerHTML = ICONS.moon;
      themeBtn.title = 'Theme: Dark (click for Light)';
    }
    try { localStorage.setItem('sessiondb.theme', theme); } catch (_) {}
  }

  const savedTheme = (() => {
    try { return localStorage.getItem('sessiondb.theme') || 'dark'; } catch (_) { return 'dark'; }
  })();
  applyTheme(THEMES.includes(savedTheme) ? savedTheme : 'dark');
  themeBtn.addEventListener('click', () => {
    const cur = document.documentElement.getAttribute('data-theme') || 'auto';
    applyTheme(THEMES[(THEMES.indexOf(cur) + 1) % THEMES.length]);
  });

  /* ---------- Sidebar toggle ---------- */
  const isMobile = () => window.matchMedia('(max-width: 860px)').matches;
  function setSidebarCollapsed(collapsed) {
    if (isMobile()) {
      shell.classList.toggle('sidebar-mobile-open', !collapsed);
      return;
    }
    shell.classList.toggle('sidebar-collapsed', collapsed);
    try { localStorage.setItem('sessiondb.sidebarCollapsed', collapsed ? '1' : '0'); } catch (_) {}
  }
  function closeMobileSidebar() {
    shell.classList.remove('sidebar-mobile-open');
  }
  try {
    if (localStorage.getItem('sessiondb.sidebarCollapsed') === '1' && !isMobile()) {
      shell.classList.add('sidebar-collapsed');
    }
  } catch (_) {}

  sidebarCollapseBtn.addEventListener('click', () => setSidebarCollapsed(true));
  sidebarExpandBtn.addEventListener('click', () => setSidebarCollapsed(false));
  sidebarBackdrop.addEventListener('click', closeMobileSidebar);

  /* ---------- Popover ---------- */
  function closePopover() {
    popoverEl.hidden = true;
    popoverEl.innerHTML = '';
    state.popoverAnchor = null;
  }

  function openPopover(anchorBtn, contentNodes) {
    if (!popoverEl.hidden && state.popoverAnchor === anchorBtn) {
      closePopover();
      return;
    }
    popoverEl.innerHTML = '';
    for (const n of contentNodes) {
      if (n) popoverEl.appendChild(n);
    }
    popoverEl.hidden = false;
    state.popoverAnchor = anchorBtn;
    const rect = anchorBtn.getBoundingClientRect();
    const popRect = popoverEl.getBoundingClientRect();
    let left = rect.right - popRect.width;
    if (left < 10) left = Math.max(10, rect.left);
    if (left + popRect.width > window.innerWidth - 10) {
      left = window.innerWidth - popRect.width - 10;
    }
    let top = rect.bottom + 6;
    if (top + popRect.height > window.innerHeight - 10) {
      top = Math.max(10, rect.top - popRect.height - 6);
    }
    popoverEl.style.left = `${Math.round(left)}px`;
    popoverEl.style.top = `${Math.round(top)}px`;
  }

  document.addEventListener('click', (e) => {
    if (popoverEl.hidden) return;
    if (popoverEl.contains(e.target)) return;
    if (state.popoverAnchor && state.popoverAnchor.contains(e.target)) return;
    closePopover();
  });
  window.addEventListener('resize', closePopover);

  /* ---------- Utilities ---------- */
  function toast(msg) {
    toastEl.textContent = msg;
    toastEl.classList.add('show');
    clearTimeout(state.toastTimer);
    state.toastTimer = setTimeout(() => toastEl.classList.remove('show'), 2100);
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
      month: 'short', day: 'numeric',
      hour: '2-digit', minute: '2-digit',
    });
  }

  function formatDate(iso) {
    if (!iso) return '';
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return '';
    return d.toLocaleDateString(undefined, {
      month: 'short', day: 'numeric', year: 'numeric',
    });
  }

  function formatRelativeShort(iso) {
    if (!iso) return '';
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return '';
    const sec = Math.max(0, Math.round((Date.now() - d.getTime()) / 1000));
    if (sec < 60) return 'now';
    const min = Math.round(sec / 60);
    if (min < 60) return `${min}m`;
    const hr = Math.round(min / 60);
    if (hr < 24) return `${hr}h`;
    const day = Math.round(hr / 24);
    if (day < 30) return `${day}d`;
    const mo = Math.round(day / 30);
    if (mo < 12) return `${mo}mo`;
    return `${Math.round(mo / 12)}y`;
  }

  function recencyBucket(iso) {
    if (!iso) return 'Older';
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return 'Older';
    const now = new Date();
    const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    const t = d.getTime();
    if (t >= startToday) return 'Today';
    if (t >= startToday - 86400000) return 'Yesterday';
    if (t >= startToday - 7 * 86400000) return 'Previous 7 Days';
    if (t >= startToday - 30 * 86400000) return 'Previous 30 Days';
    return 'Older';
  }

  function formatJson(value) {
    try { return JSON.stringify(value, null, 2); } catch (_) { return String(value); }
  }

  function basename(path) {
    if (!path) return '';
    const clean = String(path).replace(/\/+$/, '');
    const idx = clean.lastIndexOf('/');
    return idx >= 0 ? clean.slice(idx + 1) : clean;
  }

  function shortDevice(dev) {
    if (!dev) return 'unknown';
    return dev.replace(/-[0-9a-f]{8}$/i, '');
  }

  function cleanSessionTitle(title) {
    if (!title) return 'Untitled session';
    const s = String(title).trim();
    const unwrapped = s.match(/^<USER_REQUEST>\s*([\s\S]*?)(?:\s*<\/USER_REQUEST>|$)/);
    return (unwrapped ? unwrapped[1].trim() : s) || 'Untitled session';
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

  /* ---------- Lightweight CSP-safe Syntax Highlighter ---------- */
  const KW_SET = new Set([
    'async', 'await', 'break', 'case', 'catch', 'class', 'const', 'continue', 'def', 'default',
    'defer', 'do', 'elif', 'else', 'end', 'enum', 'export', 'extends', 'extern', 'false', 'finally',
    'fn', 'for', 'from', 'func', 'function', 'if', 'impl', 'import', 'in', 'interface', 'let',
    'loop', 'match', 'mod', 'module', 'mut', 'new', 'nil', 'None', 'null', 'pub', 'raise', 'ref',
    'return', 'self', 'Self', 'static', 'struct', 'super', 'switch', 'then', 'this', 'throw',
    'trait', 'true', 'True', 'False', 'try', 'type', 'typeof', 'unsafe', 'use', 'var', 'where',
    'while', 'with', 'yield', 'SELECT', 'FROM', 'WHERE', 'JOIN', 'LEFT', 'RIGHT', 'GROUP', 'BY',
    'ORDER', 'LIMIT', 'INSERT', 'INTO', 'VALUES', 'UPDATE', 'SET', 'DELETE', 'CREATE', 'TABLE',
    'AND', 'OR', 'NOT', 'AS', 'ON', 'NULL',
  ]);

  function highlightCode(raw, lang) {
    const l = (lang || '').toLowerCase();
    if (l === 'diff' || l === 'patch') {
      return raw.split('\n').map((line) => {
        const esc = escapeHtml(line);
        if (line.startsWith('+') && !line.startsWith('+++')) return `<span class="tok-add">${esc}</span>`;
        if (line.startsWith('-') && !line.startsWith('---')) return `<span class="tok-del">${esc}</span>`;
        if (line.startsWith('@@')) return `<span class="tok-f">${esc}</span>`;
        return esc;
      }).join('\n');
    }
    if (!l || l === 'text' || l === 'txt' || l === 'plain' || raw.length > 35000) {
      return escapeHtml(raw);
    }
    const hashComments = ['py', 'python', 'rb', 'ruby', 'sh', 'bash', 'zsh', 'shell', 'yaml', 'yml', 'toml', 'dockerfile'].includes(l);
    const re = hashComments
      ? /(\/\/[^\n]*|\/\*[\s\S]*?\*\/|#[^\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`|\b\d+(?:\.\d+)?\b|\b[A-Za-z_][A-Za-z0-9_]*\b)/g
      : /(\/\/[^\n]*|\/\*[\s\S]*?\*\/|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`|\b\d+(?:\.\d+)?\b|\b[A-Za-z_][A-Za-z0-9_]*\b)/g;
    let out = '';
    let last = 0;
    let m;
    while ((m = re.exec(raw)) !== null) {
      if (m.index > last) out += escapeHtml(raw.slice(last, m.index));
      const tok = m[0];
      const esc = escapeHtml(tok);
      if (tok.startsWith('//') || tok.startsWith('/*') || tok.startsWith('#')) {
        out += `<span class="tok-c">${esc}</span>`;
      } else if (tok[0] === '"' || tok[0] === "'" || tok[0] === '`') {
        out += `<span class="tok-s">${esc}</span>`;
      } else if (/^\d/.test(tok)) {
        out += `<span class="tok-n">${esc}</span>`;
      } else if (KW_SET.has(tok)) {
        out += `<span class="tok-k">${esc}</span>`;
      } else if (/^[A-Z][A-Za-z0-9_]+$/.test(tok)) {
        out += `<span class="tok-t">${esc}</span>`;
      } else if (raw[re.lastIndex] === '(') {
        out += `<span class="tok-f">${esc}</span>`;
      } else {
        out += esc;
      }
      last = re.lastIndex;
    }
    if (last < raw.length) out += escapeHtml(raw.slice(last));
    return out;
  }

  /* ---------- Safe Markdown Renderer ---------- */
  function rewriteViewerUrl(rawUrl) {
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
    if (/^\/docs(\/[a-z0-9][a-z0-9-]*)?$/i.test(rawUrl)) {
      return { href: rawUrl, internal: true };
    }
    if (/^file:\/\//i.test(rawUrl)) {
      const filePath = decodeURIComponent(rawUrl.replace(/^file:\/\//i, ''));
      return { filePath, isFile: true };
    }
    if (/^(https?:|mailto:)/i.test(rawUrl)) {
      return { href: rawUrl, internal: false };
    }
    return null;
  }

  function renderInlineMarkdown(escaped, slugTitles) {
    const slots = [];
    const stash = (html) => {
      const idx = slots.length;
      slots.push(html);
      return `\u0000SLOT${idx}\u0000`;
    };

    let s = escaped.replace(/`([^`\n]+)`/g, (_, code) => stash(`<code>${code}</code>`));

    // Wiki links [[slug]] or [[slug|Label]]
    s = s.replace(/\[\[([a-z0-9][a-z0-9-]{0,127})(?:\|([^\]]+))?\]\]/g, (_, slug, alias) => {
      const label = alias ? alias.trim() : (slugTitles && slugTitles[slug] ? escapeHtml(slugTitles[slug]) : slug);
      const href = `/docs/${slug}`;
      return stash(`<a class="wiki-link" href="${href}" data-nav="${href}">${label}</a>`);
    });

    // Markdown links [label](url)
    s = s.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (full, label, rawHref) => {
      const unescapedHref = rawHref.replace(/&amp;/g, '&');
      const target = rewriteViewerUrl(unescapedHref);
      if (!target) return full;
      if (target.isFile) {
        const cleanPath = escapeHtml(target.filePath);
        return stash(
          `<button type="button" class="file-chip" data-copy-path="${cleanPath}" title="${cleanPath} (click to copy path)">` +
          `${ICONS.file}<span>${label}</span></button>`
        );
      }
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
      if (!target || target.isFile) return full;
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

  function renderMarkdownNode(text, slugTitles) {
    const container = el('div', { class: 'md' });
    const lines = String(text || '').replace(/\r\n/g, '\n').split('\n');
    const htmlParts = [];
    let i = 0;

    function flushParagraph(buf) {
      if (!buf.length) return;
      const joined = buf.map((l) => renderInlineMarkdown(escapeHtml(l), slugTitles)).join('<br>');
      htmlParts.push(`<p>${joined}</p>`);
      buf.length = 0;
    }

    const para = [];
    while (i < lines.length) {
      const line = lines[i];

      // Fenced code block (3 or 4 backticks)
      const fence = line.match(/^\s*(`{3,})([^\s`]*)\s*$/);
      if (fence) {
        flushParagraph(para);
        const fenceStr = fence[1];
        const lang = fence[2] || '';
        const closeRe = new RegExp(`^\\s*${fenceStr}\\s*$`);
        const codeLines = [];
        i++;
        while (i < lines.length && !closeRe.test(lines[i])) {
          codeLines.push(lines[i]);
          i++;
        }
        if (i < lines.length) i++;
        const rawCode = codeLines.join('\n');
        htmlParts.push(
          `<div class="code-wrap"><div class="code-head"><span>${escapeHtml(lang || 'text')}</span>` +
          `<button type="button" class="msg-footer-btn" data-copy-code="1">${ICONS.copy}<span>Copy</span></button></div>` +
          `<pre><code>${highlightCode(rawCode, lang)}</code></pre></div>`
        );
        continue;
      }

      if (/^\s*$/.test(line)) {
        flushParagraph(para);
        i++;
        continue;
      }

      if (/^\s*(---+|\*\*\*+|___+)\s*$/.test(line)) {
        flushParagraph(para);
        htmlParts.push('<hr>');
        i++;
        continue;
      }

      const heading = line.match(/^(#{1,6})\s+(.*)$/);
      if (heading) {
        flushParagraph(para);
        const lvl = heading[1].length;
        htmlParts.push(`<h${lvl}>${renderInlineMarkdown(escapeHtml(heading[2]), slugTitles)}</h${lvl}>`);
        i++;
        continue;
      }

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
        const ths = headers.map((h) => `<th>${renderInlineMarkdown(escapeHtml(h), slugTitles)}</th>`).join('');
        const trs = rows.map((r) => `<tr>${r.map((c) => `<td>${renderInlineMarkdown(escapeHtml(c), slugTitles)}</td>`).join('')}</tr>`).join('');
        htmlParts.push(`<div class="table-wrap"><table><thead><tr>${ths}</tr></thead><tbody>${trs}</tbody></table></div>`);
        continue;
      }

      // Blockquote & GitHub-style alerts
      if (/^>\s?/.test(line)) {
        flushParagraph(para);
        const qLines = [];
        while (i < lines.length && /^>\s?/.test(lines[i])) {
          qLines.push(lines[i].replace(/^>\s?/, ''));
          i++;
        }
        const alertMatch = qLines[0]?.match(/^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\s*(.*)$/i);
        if (alertMatch) {
          const kind = alertMatch[1].toLowerCase();
          const bodyLines = [];
          if (alertMatch[2]) bodyLines.push(alertMatch[2]);
          bodyLines.push(...qLines.slice(1));
          const bodyHtml = bodyLines.map((l) => renderInlineMarkdown(escapeHtml(l), slugTitles)).join('<br>');
          htmlParts.push(`<div class="alert alert-${kind}"><div class="alert-title">${escapeHtml(alertMatch[1].toUpperCase())}</div><div>${bodyHtml}</div></div>`);
        } else {
          htmlParts.push(`<blockquote>${qLines.map((l) => renderInlineMarkdown(escapeHtml(l), slugTitles)).join('<br>')}</blockquote>`);
        }
        continue;
      }

      if (/^\s*[-*+]\s+/.test(line)) {
        flushParagraph(para);
        const items = [];
        while (i < lines.length && /^\s*[-*+]\s+/.test(lines[i])) {
          items.push(lines[i].replace(/^\s*[-*+]\s+/, ''));
          i++;
        }
        htmlParts.push(`<ul>${items.map((it) => `<li>${renderInlineMarkdown(escapeHtml(it), slugTitles)}</li>`).join('')}</ul>`);
        continue;
      }

      if (/^\s*\d+\.\s+/.test(line)) {
        flushParagraph(para);
        const items = [];
        while (i < lines.length && /^\s*\d+\.\s+/.test(lines[i])) {
          items.push(lines[i].replace(/^\s*\d+\.\s+/, ''));
          i++;
        }
        htmlParts.push(`<ol>${items.map((it) => `<li>${renderInlineMarkdown(escapeHtml(it), slugTitles)}</li>`).join('')}</ol>`);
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
    container.querySelectorAll('button[data-copy-path]').forEach((btn) => {
      btn.addEventListener('click', () => {
        copyText(btn.getAttribute('data-copy-path') || '', 'Copied file path');
      });
    });
    return container;
  }

  /* ---------- Prompt Envelope Parsing ---------- */
  function parseUserMessageText(text) {
    const trimmed = String(text || '').trim();
    const sysMatch = trimmed.match(/<SYSTEM_MESSAGE>([\s\S]*?)<\/SYSTEM_MESSAGE>/);
    if (sysMatch && /^The following is a <SYSTEM_MESSAGE>/i.test(trimmed)) {
      return { isSystemNotification: true, systemBody: sysMatch[1].trim(), body: '', settingsNotice: null };
    }
    const userReq = trimmed.match(/^<USER_REQUEST>\s*([\s\S]*?)\s*<\/USER_REQUEST>([\s\S]*)$/);
    if (userReq) {
      const rest = userReq[2] || '';
      const settingsMatch = rest.match(/<USER_SETTINGS_CHANGE>\s*([\s\S]*?)\s*<\/USER_SETTINGS_CHANGE>/);
      let settingsNotice = null;
      if (settingsMatch) {
        const m = settingsMatch[1].match(/changed setting `([^`]+)` from .*? to ([^.\n]+)/i);
        settingsNotice = m ? `${m[1]} → ${m[2]}` : null;
      }
      return { isSystemNotification: false, body: userReq[1].trim(), settingsNotice };
    }
    const msgTag = trimmed.match(/^<message\b[^>]*>\s*([\s\S]*?)\s*<\/message>$/);
    if (msgTag) {
      return { isSystemNotification: false, body: msgTag[1].trim(), settingsNotice: null };
    }
    return { isSystemNotification: false, body: trimmed, settingsNotice: null };
  }

  function isSystemNotificationMessage(msg) {
    if (msg.role === 'system' && msg.origin !== 'harness') return true;
    if (msg.role === 'user' && msg.content.length === 1 && msg.content[0].type === 'text') {
      return parseUserMessageText(msg.content[0].text).isSystemNotification;
    }
    return false;
  }

  /* ---------- Tool Step Presentation ---------- */
  function describeToolCall(call) {
    const name = call.name || 'tool';
    const lname = name.toLowerCase();
    const inp = call.input?.encoding === 'json' && call.input?.value && typeof call.input.value === 'object'
      ? call.input.value
      : null;

    if (lname === 'run_command' || lname === 'bash' || lname === 'exec' || lname === 'exec_command' || lname === 'shell') {
      const cmd = inp?.CommandLine || inp?.command || inp?.cmd || (typeof call.input?.value === 'string' ? call.input.value : '');
      const summary = inp?.toolSummary || inp?.description;
      return {
        kind: 'command',
        icon: 'terminal',
        label: summary || (cmd ? `Ran ${cmd.split('\n')[0].slice(0, 64)}` : 'Ran command'),
        sub: summary && cmd ? cmd.split('\n')[0].slice(0, 56) : '',
        command: cmd,
      };
    }

    if (lname === 'read_file' || lname === 'read' || lname === 'view_file' || lname === 'view_file_outline') {
      const p = inp?.Path || inp?.file_path || inp?.AbsolutePath || inp?.path || '';
      const range = inp?.StartLine && inp?.EndLine ? `L${inp.StartLine}–L${inp.EndLine}` : (inp?.StartLine ? `L${inp.StartLine}+` : '');
      return {
        kind: 'read',
        icon: 'file',
        label: p ? `Read ${basename(p)}` : 'Read file',
        sub: range || (p && p !== basename(p) ? p : ''),
        path: p,
      };
    }

    if (lname === 'edit_file' || lname === 'edit' || lname === 'replace_file_content' || lname === 'multi_replace_file_content') {
      const p = inp?.Path || inp?.file_path || inp?.TargetFile || inp?.path || '';
      return {
        kind: 'edit',
        icon: 'edit',
        label: p ? `Edited ${basename(p)}` : 'Edited file',
        sub: p && p !== basename(p) ? p : '',
        path: p,
        target: inp?.Target || inp?.old_string || inp?.TargetContent || null,
        replacement: inp?.Replacement || inp?.new_string || inp?.ReplacementContent || null,
        edits: Array.isArray(inp?.Edits) ? inp.Edits : null,
      };
    }

    if (lname === 'write_file' || lname === 'write' || lname === 'write_to_file') {
      const p = inp?.Path || inp?.file_path || inp?.TargetFile || inp?.path || '';
      return {
        kind: 'write',
        icon: 'edit',
        label: p ? `Wrote ${basename(p)}` : 'Wrote file',
        sub: p && p !== basename(p) ? p : '',
        path: p,
      };
    }

    if (lname.includes('search') || lname.includes('grep') || lname.includes('glob') || lname.includes('find')) {
      const q = inp?.query || inp?.Query || inp?.pattern || inp?.Pattern || '';
      return {
        kind: 'search',
        icon: 'search',
        label: q ? `Searched "${String(q).slice(0, 56)}"` : `Ran ${name}`,
        sub: inp?.Path || inp?.path || '',
      };
    }

    if (lname === 'invoke_subagent' || lname === 'agent') {
      const role = inp?.Role || inp?.description || inp?.TypeName || 'subagent';
      return {
        kind: 'subagent',
        icon: 'sparkle',
        label: `Delegated to ${role}`,
        sub: inp?.TypeName && inp?.Role ? inp.TypeName : '',
      };
    }

    const hint = inp ? (inp.Path || inp.path || inp.url || inp.query || inp.Action || '') : '';
    return {
      kind: 'other',
      icon: 'tool',
      label: name,
      sub: hint ? String(hint).slice(0, 54) : '',
    };
  }

  function cleanCommandOutput(raw) {
    let text = String(raw || '');
    let meta = '';
    const dur = text.match(/^Duration:\s*([^\n]+)\n/m);
    const created = text.match(/^Created At:\s*([^\n]+)\n/m);
    const completed = text.match(/^Completed At:\s*([^\n]+)\n/m);
    const exitM = text.match(/^Command exited with code (\d+)\.\s*\n/m);
    if (created) text = text.replace(created[0], '');
    if (completed) text = text.replace(completed[0], '');
    if (dur) {
      meta += dur[1].trim();
      text = text.replace(dur[0], '');
    }
    if (exitM) {
      meta += (meta ? ' · ' : '') + `exit ${exitM[1]}`;
      text = text.replace(exitM[0], '');
    }
    text = text.replace(/^\s*Command output:\s*\n?/, '').trim();
    return { text, meta };
  }

  /* ---------- Group Flat Messages into Antigravity Turns ---------- */
  function groupMessages(messages, anchorId) {
    const items = [];
    let currentTurn = null;
    let currentActivity = null;
    let harnessBuf = [];

    function flushHarness() {
      if (!harnessBuf.length) return;
      items.push({ type: 'harness_group', messages: harnessBuf });
      harnessBuf = [];
    }

    function ensureTurn() {
      flushHarness();
      if (!currentTurn) {
        currentTurn = { type: 'assistant_turn', parts: [], stepsSnapshot: null };
        items.push(currentTurn);
      }
      return currentTurn;
    }

    function ensureActivity() {
      const turn = ensureTurn();
      if (!currentActivity) {
        currentActivity = {
          type: 'activity',
          focusLabel: null,
          entries: [],
          pendingCalls: [],
          hasAnchor: false,
          errorCount: 0,
        };
        turn.parts.push(currentActivity);
      }
      return currentActivity;
    }

    function closeActivity() {
      currentActivity = null;
    }

    function closeTurn() {
      currentActivity = null;
      currentTurn = null;
    }

    for (const msg of messages) {
      const isAnchor = Boolean(anchorId && msg.id === anchorId);

      // Harness / system prompt messages
      if (msg.origin === 'harness') {
        closeTurn();
        harnessBuf.push(msg);
        continue;
      }

      // Antigravity background task notifications (<SYSTEM_MESSAGE>)
      if (isSystemNotificationMessage(msg)) {
        const act = ensureActivity();
        const rawText = (msg.content || [])
          .filter((b) => b.type === 'text')
          .map((b) => b.text || '')
          .join('\n');
        const parsed = parseUserMessageText(rawText);
        const body = parsed.isSystemNotification ? parsed.systemBody : rawText;
        let label = 'System notification';
        const taskDone = body.match(/Task id "[^"]*\/([^"]+)" finished/);
        if (taskDone) label = `Background task ${taskDone[1]} finished`;
        else if (body.includes('finished')) label = 'Background task finished';
        if (isAnchor) act.hasAnchor = true;
        act.entries.push({
          kind: 'system',
          msg,
          isAnchor,
          label,
          body,
        });
        continue;
      }

      // User prompt
      if (msg.role === 'user') {
        flushHarness();
        closeTurn();
        items.push({ type: 'user', msg, isAnchor });
        continue;
      }

      // Tool result messages (pair with pending tool calls in current activity)
      if (msg.role === 'tool') {
        const act = ensureActivity();
        if (isAnchor) act.hasAnchor = true;
        const blocks = msg.content || [];
        if (!blocks.length) continue;
        for (const b of blocks) {
          if (b.type === 'tool_result' || (b.type === 'content_reference' && b.original_type === 'tool_result')) {
            let match = null;
            if (b.call_id) {
              const idx = act.pendingCalls.findIndex((c) => c.callId === b.call_id);
              if (idx >= 0) match = act.pendingCalls.splice(idx, 1)[0];
            } else if (act.pendingCalls.length) {
              match = act.pendingCalls.shift();
            }
            if (b.status === 'error') act.errorCount++;
            if (match && !match.suppressed) {
              match.result = b;
              match.resultMsg = msg;
              if (isAnchor) match.isAnchor = true;
            } else if (!match || isAnchor) {
              act.entries.push({
                kind: 'tool',
                msg,
                resultMsg: msg,
                call: null,
                result: b,
                desc: { kind: 'other', icon: 'tool', label: 'Tool output', sub: '' },
                isAnchor,
              });
            }
          } else {
            act.entries.push({
              kind: 'raw_block',
              msg,
              block: b,
              isAnchor,
            });
          }
        }
        continue;
      }

      // Assistant message (may contain reasoning, tool calls, prose text, artifacts)
      const turn = ensureTurn();
      const blocks = msg.content || [];
      const proseBlocks = [];

      for (const b of blocks) {
        if (b.type === 'reasoning') {
          const text = (b.text || '').trim();
          // Skip empty redacted 0-char placeholders unless cited
          if (!text && !isAnchor) continue;
          const act = ensureActivity();
          if (isAnchor) act.hasAnchor = true;
          act.entries.push({
            kind: 'thought',
            msg,
            block: b,
            text,
            isAnchor,
          });
        } else if (b.type === 'tool_call') {
          const name = (b.name || '').toLowerCase();
          const val = b.input?.encoding === 'json' ? b.input.value : null;
          const act = ensureActivity();
          if (isAnchor) act.hasAnchor = true;

          // Special Antigravity UI meta-tools: absorb gracefully into focus/checklist!
          if (name === 'update_focus' && val?.focus && !isAnchor) {
            act.focusLabel = val.focus;
            // Still track in pendingCalls so its "OK" tool_result pairs & stays quiet
            act.pendingCalls.push({ callId: b.call_id || null, suppressed: true });
            continue;
          }
          if (name === 'update_steps' && Array.isArray(val?.steps) && !isAnchor) {
            turn.stepsSnapshot = val.steps;
            act.pendingCalls.push({ callId: b.call_id || null, suppressed: true });
            continue;
          }

          const entry = {
            kind: 'tool',
            msg,
            resultMsg: null,
            callId: b.call_id || null,
            call: b,
            result: null,
            desc: describeToolCall(b),
            isAnchor,
          };
          act.entries.push(entry);
          act.pendingCalls.push(entry);
        } else if (b.type === 'text') {
          if ((b.text || '').trim() || isAnchor) {
            proseBlocks.push(b);
          }
        } else if (b.type === 'artifact') {
          proseBlocks.push(b);
        } else if (b.type === 'content_reference') {
          if (b.original_type === 'tool_call' || b.original_type === 'tool_result' || b.original_type === 'reasoning') {
            const act = ensureActivity();
            if (isAnchor) act.hasAnchor = true;
            act.entries.push({ kind: 'raw_block', msg, block: b, isAnchor });
          } else {
            proseBlocks.push(b);
          }
        } else {
          const act = ensureActivity();
          if (isAnchor) act.hasAnchor = true;
          act.entries.push({ kind: 'raw_block', msg, block: b, isAnchor });
        }
      }

      if (proseBlocks.length || (isAnchor && !blocks.length)) {
        closeActivity();
        turn.parts.push({
          type: 'prose',
          msg,
          blocks: proseBlocks,
          isAnchor,
        });
      }
    }

    flushHarness();
    return items;
  }

  function summarizeActivity(act) {
    const counts = { command: 0, read: 0, edit: 0, search: 0, thought: 0, other: 0 };
    for (const e of act.entries) {
      if (e.kind === 'thought') counts.thought++;
      else if (e.kind === 'tool') {
        if (e.desc.kind === 'command') counts.command++;
        else if (e.desc.kind === 'read') counts.read++;
        else if (e.desc.kind === 'edit' || e.desc.kind === 'write') counts.edit++;
        else if (e.desc.kind === 'search') counts.search++;
        else counts.other++;
      } else {
        counts.other++;
      }
    }
    const parts = [];
    if (counts.command) parts.push(`${counts.command} ${counts.command === 1 ? 'command' : 'commands'}`);
    if (counts.read) parts.push(`${counts.read} ${counts.read === 1 ? 'read' : 'reads'}`);
    if (counts.edit) parts.push(`${counts.edit} ${counts.edit === 1 ? 'edit' : 'edits'}`);
    if (counts.search) parts.push(`${counts.search} ${counts.search === 1 ? 'search' : 'searches'}`);
    if (counts.other) parts.push(`${counts.other} ${counts.other === 1 ? 'step' : 'steps'}`);

    if (act.focusLabel) {
      return {
        title: act.focusLabel,
        meta: parts.length ? parts.join(' · ') : (counts.thought ? `${counts.thought} ${counts.thought === 1 ? 'thought' : 'thoughts'}` : ''),
      };
    }

    if (!parts.length && counts.thought) {
      const firstThought = act.entries.find((e) => e.kind === 'thought' && e.text);
      const preview = firstThought ? firstThought.text.replace(/\s+/g, ' ').slice(0, 72) : '';
      return {
        title: counts.thought === 1 ? 'Thought' : `Thought (${counts.thought})`,
        meta: preview ? (preview.length >= 72 ? `${preview}…` : preview) : '',
      };
    }

    const totalTools = counts.command + counts.read + counts.edit + counts.search + counts.other;
    if (totalTools === 1) {
      const onlyTool = act.entries.find((e) => e.kind === 'tool');
      if (onlyTool) {
        return {
          title: onlyTool.desc.label,
          meta: counts.thought ? 'with thoughts' : '',
        };
      }
    }

    return {
      title: parts.length ? `Ran ${parts.join(', ')}` : 'Agent activity',
      meta: counts.thought ? `${counts.thought} ${counts.thought === 1 ? 'thought' : 'thoughts'}` : '',
    };
  }

  /* ---------- Rendering Blocks & Steps ---------- */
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
      el('a', { class: 'pill-btn', href: url }, `Download artifact (${b.media_type})`)
    );
  }

  function renderTruncatedInline(msg, onLoaded) {
    const btn = el('button', {
      type: 'button',
      class: 'text-btn',
      text: 'Load full content',
      onclick: async () => {
        btn.disabled = true;
        btn.textContent = 'Loading…';
        try {
          const full = await apiGet(`/api/messages/${msg.id}/content`);
          onLoaded(full.content || []);
          toast('Loaded full content');
        } catch (err) {
          btn.disabled = false;
          btn.textContent = 'Retry';
          toast(`Error: ${err.message}`);
        }
      },
    });
    return el('div', { class: 'truncated-inline' },
      el('span', { text: 'Shortened preview (>64 KiB)' }),
      btn
    );
  }

  function renderMessageFooter(msg, copyMarkdownText, isAnchor) {
    const permalink = `/messages/${msg.id}`;
    const fullUrl = `${window.location.origin}${permalink}`;
    const copyBtn = copyMarkdownText ? el('button', {
      type: 'button',
      class: 'msg-footer-btn',
      title: 'Copy message text',
      onclick: () => copyText(copyMarkdownText, 'Copied message'),
    }, svgSpan('', 'copy'), el('span', { text: 'Copy' })) : null;

    return el('div', { class: 'msg-footer' },
      isAnchor ? el('span', { class: 'cited-pill', text: 'Cited' }) : null,
      copyBtn,
      el('button', {
        type: 'button',
        class: 'msg-footer-btn',
        title: 'Copy direct viewer link',
        onclick: () => copyText(fullUrl, 'Copied link'),
      }, svgSpan('', 'link'), el('span', { text: 'Link' })),
      el('button', {
        type: 'button',
        class: 'msg-footer-btn',
        title: `sessiondb messages show ${msg.id} -C 2`,
        onclick: () => copyText(`sessiondb messages show ${msg.id} -C 2`, 'Copied CLI command'),
      }, el('span', { text: 'CLI' })),
      el('a', { class: 'msg-footer-btn mono', href: permalink, 'data-nav': permalink, title: 'Focus this message' }, `#${msg.sequence}`),
      msg.timestamp ? el('span', { class: 'footer-sep', text: '·' }) : null,
      msg.timestamp ? el('span', { title: msg.timestamp, text: formatTime(msg.timestamp) }) : null,
      msg.model ? el('span', { class: 'footer-sep', text: '·' }) : null,
      msg.model ? el('span', { class: 'mono', text: msg.model }) : null
    );
  }

  function renderToolStepDetail(entry) {
    const body = el('div', { class: 'step-body' });
    const desc = entry.desc;

    // 1. Input section (Command / Diff / Args)
    if (entry.call) {
      if (desc.kind === 'command' && desc.command) {
        body.appendChild(
          el('div', { class: 'step-section' },
            el('div', { class: 'step-section-head' },
              el('span', { text: 'Command' }),
              el('button', {
                type: 'button',
                class: 'msg-footer-btn',
                onclick: () => copyText(desc.command, 'Copied command'),
              }, svgSpan('', 'copy'), el('span', { text: 'Copy' }))
            ),
            el('pre', { class: 'step-pre', text: `$ ${desc.command}` })
          )
        );
      } else if (desc.kind === 'edit' && (desc.target !== null || desc.replacement !== null || desc.edits)) {
        const pairs = desc.edits || [{ Target: desc.target, Replacement: desc.replacement }];
        const sec = el('div', { class: 'step-section' },
          el('div', { class: 'step-section-head' },
            el('span', { text: desc.path || 'Edit' })
          )
        );
        for (const p of pairs) {
          if (p.Target) sec.appendChild(el('pre', { class: 'diff-del', text: p.Target }));
          if (p.Replacement) sec.appendChild(el('pre', { class: 'diff-add', text: p.Replacement }));
        }
        body.appendChild(sec);
      } else {
        const inputText = entry.call.input?.encoding === 'json'
          ? formatJson(entry.call.input.value)
          : String(entry.call.input?.value ?? '');
        if (inputText) {
          body.appendChild(
            el('div', { class: 'step-section' },
              el('div', { class: 'step-section-head' }, el('span', { text: 'Input' })),
              el('pre', { class: 'step-pre', text: inputText })
            )
          );
        }
      }
    }

    // 2. Output section
    if (entry.result) {
      const outSec = el('div', { class: 'step-section' });
      const resBlocks = entry.result.content || [];
      const firstText = resBlocks.length === 1 && resBlocks[0].type === 'text' ? resBlocks[0].text : null;

      if (desc.kind === 'command' && firstText !== null) {
        const cleaned = cleanCommandOutput(firstText);
        outSec.appendChild(
          el('div', { class: 'step-section-head' },
            el('span', { text: cleaned.meta ? `Output · ${cleaned.meta}` : 'Output' }),
            cleaned.text ? el('button', {
              type: 'button',
              class: 'msg-footer-btn',
              onclick: () => copyText(cleaned.text, 'Copied output'),
            }, svgSpan('', 'copy'), el('span', { text: 'Copy' })) : null
          )
        );
        outSec.appendChild(el('pre', { class: 'step-pre', text: cleaned.text || '(no output)' }));
      } else {
        outSec.appendChild(
          el('div', { class: 'step-section-head' },
            el('span', { text: entry.result.status ? `Output (${entry.result.status})` : 'Output' })
          )
        );
        if (!resBlocks.length) {
          outSec.appendChild(el('pre', { class: 'step-pre', text: '(empty output)' }));
        } else {
          for (const ob of resBlocks) {
            if (ob.type === 'text') outSec.appendChild(el('pre', { class: 'step-pre', text: ob.text || '' }));
            else if (ob.type === 'json') outSec.appendChild(el('pre', { class: 'step-pre', text: formatJson(ob.value) }));
            else if (ob.type === 'artifact') outSec.appendChild(renderArtifactBlock(ob));
            else outSec.appendChild(el('pre', { class: 'step-pre', text: formatJson(ob) }));
          }
        }
      }
      if (entry.resultMsg?.truncated) {
        const wrap = el('div', { class: 'pad-truncated' });
        wrap.appendChild(renderTruncatedInline(entry.resultMsg, (fullBlocks) => {
          outSec.innerHTML = '';
          outSec.appendChild(el('div', { class: 'step-section-head' }, el('span', { text: 'Full output' })));
          for (const fb of fullBlocks) {
            if (fb.type === 'tool_result') {
              for (const ob of fb.content || []) {
                outSec.appendChild(el('pre', { class: 'step-pre', text: ob.type === 'text' ? (ob.text || '') : formatJson(ob) }));
              }
            } else {
              outSec.appendChild(el('pre', { class: 'step-pre', text: fb.type === 'text' ? (fb.text || '') : formatJson(fb) }));
            }
          }
        }));
        outSec.appendChild(wrap);
      }
      body.appendChild(outSec);
    }

    return body;
  }

  function renderActivityEntry(entry) {
    if (entry.kind === 'thought') {
      const preview = entry.text ? entry.text.replace(/\s+/g, ' ').slice(0, 80) : '(redacted)';
      const det = el('details', {
        class: `step-item step-thought${entry.isAnchor ? ' is-anchor' : ''}`,
        id: entry.isAnchor ? `msg-${entry.msg.id}` : null,
        'data-kind': 'thought',
        open: entry.isAnchor || state.viewPrefs.expandThoughts,
      },
        el('summary', {},
          svgSpan('chev', 'chevron'),
          svgSpan('step-icon', 'thought'),
          el('span', { class: 'step-label', text: 'Thought' }),
          el('span', { class: 'step-sub', text: preview.length >= 80 ? `${preview}…` : preview }),
          entry.isAnchor ? el('span', { class: 'cited-pill', text: 'Cited' }) : null
        ),
        el('div', { class: 'step-body' }, renderMarkdownNode(entry.text || '(redacted)'))
      );
      return det;
    }

    if (entry.kind === 'system') {
      return el('details', {
        class: `step-item${entry.isAnchor ? ' is-anchor' : ''}`,
        id: `msg-${entry.msg.id}`,
        'data-kind': 'tool',
        open: entry.isAnchor,
      },
        el('summary', {},
          svgSpan('chev', 'chevron'),
          svgSpan('step-icon', 'bell'),
          el('span', { class: 'step-label', text: entry.label }),
          entry.isAnchor ? el('span', { class: 'cited-pill', text: 'Cited' }) : null
        ),
        el('div', { class: 'step-body' }, el('pre', { class: 'step-pre', text: entry.body }))
      );
    }

    if (entry.kind === 'tool') {
      const status = entry.result?.status;
      const statusEl = status === 'error'
        ? el('span', { class: 'step-status step-status-err', title: 'Error' }, svgSpan('', 'x'))
        : status === 'success'
          ? el('span', { class: 'step-status step-status-ok', title: 'Succeeded' }, svgSpan('', 'check'))
          : null;
      const anchorMsgId = entry.isAnchor
        ? (entry.resultMsg?.id || entry.msg.id)
        : entry.msg.id;
      const det = el('details', {
        class: `step-item${entry.isAnchor ? ' is-anchor' : ''}`,
        id: `msg-${anchorMsgId}`,
        'data-kind': 'tool',
        open: entry.isAnchor,
      },
        el('summary', { title: entry.desc.path || entry.desc.command || entry.desc.label },
          svgSpan('chev', 'chevron'),
          svgSpan('step-icon', entry.desc.icon),
          el('span', { class: 'step-label', text: entry.desc.label }),
          entry.desc.sub ? el('span', { class: 'step-sub', text: entry.desc.sub }) : null,
          entry.isAnchor ? el('span', { class: 'cited-pill', text: 'Cited' }) : null,
          statusEl
        ),
        renderToolStepDetail(entry)
      );
      return det;
    }

    return el('details', {
      class: `step-item${entry.isAnchor ? ' is-anchor' : ''}`,
      id: entry.isAnchor ? `msg-${entry.msg.id}` : null,
      'data-kind': 'tool',
      open: entry.isAnchor,
    },
      el('summary', {},
        svgSpan('chev', 'chevron'),
        svgSpan('step-icon', 'tool'),
        el('span', { class: 'step-label', text: entry.block?.type || 'Block' })
      ),
      el('div', { class: 'step-body' }, el('pre', { class: 'step-pre', text: formatJson(entry.block) }))
    );
  }

  function renderStepsChecklist(steps) {
    if (!steps || !steps.length) return null;
    const doneCount = steps.filter((s) => s.status === 'done').length;
    const list = el('ul', { class: 'steps-list' },
      ...steps.map((s) => {
        const icon = s.status === 'done' ? 'check'
          : s.status === 'failed' ? 'x'
          : s.status === 'in_progress' ? 'dot'
          : 'circle';
        return el('li', { 'data-status': s.status || 'pending' },
          el('span', { class: 'step-check', 'data-status': s.status || 'pending' }, svgSpan('', icon)),
          el('span', { text: s.title || '' })
        );
      })
    );
    const hasActive = steps.some((s) => s.status === 'in_progress' || s.status === 'failed');
    return el('details', { class: 'steps-card', open: hasActive },
      el('summary', {},
        svgSpan('chev', 'chevron'),
        svgSpan('step-icon', 'checklist'),
        el('span', { text: `Plan steps (${doneCount}/${steps.length} done)` })
      ),
      list
    );
  }

  function renderUserTurn(item) {
    const { msg, isAnchor } = item;
    const nodes = [];
    let settingsNotice = null;
    let rawCopy = [];

    const bubble = el('div', { class: 'user-bubble' });

    function populate(blocks, truncated) {
      bubble.innerHTML = '';
      rawCopy = [];
      for (const b of blocks) {
        if (b.type === 'text') {
          const parsed = parseUserMessageText(b.text || '');
          if (parsed.settingsNotice) settingsNotice = parsed.settingsNotice;
          rawCopy.push(parsed.body);
          bubble.appendChild(renderMarkdownNode(parsed.body));
        } else if (b.type === 'artifact') {
          bubble.appendChild(renderArtifactBlock(b));
        } else if (b.type === 'content_reference') {
          bubble.appendChild(el('span', { class: 'cited-pill', text: `[${b.original_type || 'block'} truncated]` }));
        }
      }
      if (!bubble.childNodes.length) {
        bubble.appendChild(el('span', { class: 'muted-empty', text: '(empty message)' }));
      }
      if (truncated) {
        bubble.appendChild(renderTruncatedInline(msg, (fullBlocks) => populate(fullBlocks, false)));
      }
    }

    populate(msg.content || [], Boolean(msg.truncated));

    if (settingsNotice) {
      nodes.push(el('div', { class: 'inline-notice', text: settingsNotice }));
    }

    const wrap = el('div', {
      class: `user-turn${isAnchor ? ' is-anchor' : ''}`,
      id: `msg-${msg.id}`,
    },
      bubble,
      renderMessageFooter(msg, rawCopy.join('\n\n'), isAnchor)
    );
    nodes.push(wrap);
    return nodes;
  }

  function renderAssistantTurn(turn) {
    const container = el('div', { class: 'assistant-turn' });

    for (const part of turn.parts) {
      if (part.type === 'activity') {
        if (!part.entries.length) continue;
        const sum = summarizeActivity(part);
        const det = el('details', {
          class: 'activity-group',
          'data-activity-group': '1',
          open: part.hasAnchor || state.viewPrefs.expandActivity,
        },
          el('summary', {},
            svgSpan('chev', 'chevron'),
            el('span', { class: 'activity-summary-text', text: sum.title }),
            sum.meta ? el('span', { class: 'activity-count', text: `· ${sum.meta}` }) : null,
            part.errorCount ? el('span', { class: 'activity-err-dot', text: `· ${part.errorCount} ${part.errorCount === 1 ? 'error' : 'errors'}` }) : null
          ),
          el('div', { class: 'activity-timeline' }, ...part.entries.map(renderActivityEntry))
        );
        container.appendChild(det);
      } else if (part.type === 'prose') {
        const { msg, isAnchor } = part;
        const proseWrap = el('div', {
          class: `assistant-prose-block${isAnchor ? ' is-anchor' : ''}`,
          id: `msg-${msg.id}`,
        });

        function populateProse(blocks, truncated) {
          proseWrap.innerHTML = '';
          const copyParts = [];
          for (const b of blocks) {
            if (b.type === 'text') {
              copyParts.push(b.text || '');
              proseWrap.appendChild(renderMarkdownNode(b.text || ''));
            } else if (b.type === 'artifact') {
              proseWrap.appendChild(renderArtifactBlock(b));
            } else if (b.type === 'content_reference') {
              proseWrap.appendChild(el('span', { class: 'cited-pill', text: `[${b.original_type || 'block'} truncated]` }));
            }
          }
          if (truncated) {
            proseWrap.appendChild(renderTruncatedInline(msg, (fullBlocks) => {
              const onlyProse = fullBlocks.filter((fb) => fb.type === 'text' || fb.type === 'artifact');
              populateProse(onlyProse.length ? onlyProse : fullBlocks, false);
            }));
          }
          proseWrap.appendChild(renderMessageFooter(msg, copyParts.join('\n\n'), isAnchor));
        }

        populateProse(part.blocks, Boolean(msg.truncated));
        container.appendChild(proseWrap);
      }
    }

    if (turn.stepsSnapshot) {
      const checklist = renderStepsChecklist(turn.stepsSnapshot);
      // Insert checklist before the last prose block (or at end)
      const proseBlocks = container.querySelectorAll(':scope > .assistant-prose-block');
      if (proseBlocks.length) {
        container.insertBefore(checklist, proseBlocks[proseBlocks.length - 1]);
      } else {
        container.appendChild(checklist);
      }
    }

    return container;
  }

  function renderHarnessGroup(group, anchorId) {
    const hasAnchor = group.messages.some((m) => anchorId && m.id === anchorId);
    const body = el('div', { class: 'harness-group-body' });
    for (const m of group.messages) {
      const isA = Boolean(anchorId && m.id === anchorId);
      const raw = (m.content || []).map((b) => (b.type === 'text' ? b.text : formatJson(b))).join('\n\n');
      body.appendChild(
        el('details', {
          class: `step-item${isA ? ' is-anchor' : ''}`,
          id: `msg-${m.id}`,
          open: isA,
        },
          el('summary', {},
            svgSpan('chev', 'chevron'),
            el('span', { class: 'step-label', text: `${m.role} · #${m.sequence}` }),
            el('span', { class: 'step-sub', text: `${raw.length.toLocaleString()} chars` })
          ),
          el('div', { class: 'step-body' }, el('pre', { class: 'step-pre', text: raw || '(empty)' }))
        )
      );
    }
    return el('details', {
      class: 'harness-group',
      'data-harness-group': '1',
      open: hasAnchor || state.viewPrefs.showHarness,
    },
      el('summary', {},
        svgSpan('chev', 'chevron'),
        el('span', { text: `${group.messages.length} system ${group.messages.length === 1 ? 'instruction' : 'instructions'}` })
      ),
      body
    );
  }

  /* ---------- Sidebar Sessions List ---------- */
  async function loadStatus() {
    try {
      const data = await apiGet('/api/status');
      state.serverUrl = data.server;
      let hostLabel = data.server;
      try { hostLabel = new URL(data.server).host; } catch (_) {}
      statusEl.className = 'status-inline ok';
      statusEl.title = `Connected to ${data.server} (server ${data.info.server_version})`;
      statusEl.querySelector('.status-label').textContent = hostLabel;
    } catch (err) {
      statusEl.className = 'status-inline err';
      statusEl.title = err.message;
      statusEl.querySelector('.status-label').textContent = 'Server offline';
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

      if (state.members.length > 1) {
        filterMemberSel.hidden = false;
        filterMemberSel.innerHTML = '<option value="">All members</option>';
        for (const m of state.members) filterMemberSel.appendChild(el('option', { value: m, text: m }));
      }
      if (state.devices.length) {
        filterDeviceSel.hidden = false;
        filterDeviceSel.innerHTML = '<option value="">All devices</option>';
        for (const d of state.devices) filterDeviceSel.appendChild(el('option', { value: d, text: shortDevice(d) }));
      }
    } catch (_) {}
  }

  function updateSidebarActiveHighlight() {
    sidebarSessionsEl.querySelectorAll('.session-item').forEach((a) => {
      a.classList.toggle('active', a.getAttribute('data-sid') === state.activeSessionId);
    });
    navHome.classList.toggle('active', state.activeRoute === 'home');
    if (navDocs) navDocs.classList.toggle('active', state.activeRoute === 'docs');
  }

  function renderSidebarSessions() {
    sidebarSessionsEl.innerHTML = '';
    if (!state.sidebarSessions.length) {
      sidebarSessionsEl.appendChild(el('div', { class: 'sidebar-empty', text: 'No matching sessions.' }));
      return;
    }

    let lastBucket = null;
    for (const s of state.sidebarSessions) {
      const bucket = recencyBucket(s.updated_at || s.started_at);
      if (bucket !== lastBucket) {
        sidebarSessionsEl.appendChild(el('div', { class: 'sidebar-group-label', text: bucket }));
        lastBucket = bucket;
      }
      const href = `/sessions/${s.id}`;
      const title = cleanSessionTitle(s.title);
      const tooltip = `${title}\n${s.harness} · ${s.member || 'unattributed'} @ ${shortDevice(s.device_label)} · ${s.message_count} msgs`;
      sidebarSessionsEl.appendChild(
        el('a', {
          class: `session-item${s.id === state.activeSessionId ? ' active' : ''}`,
          href,
          'data-nav': href,
          'data-sid': s.id,
          title: tooltip,
        },
          el('span', { class: 'session-dot', 'data-harness': s.harness }),
          el('span', { class: 'session-item-title', text: title }),
          el('span', { class: 'session-item-time', text: formatRelativeShort(s.updated_at || s.started_at) })
        )
      );
    }

    if (state.sidebarCursor) {
      const btn = el('button', {
        type: 'button',
        class: 'sidebar-more',
        text: 'Load older sessions',
        onclick: async () => {
          btn.disabled = true;
          btn.textContent = 'Loading…';
          await loadSidebarSessions(true);
        },
      });
      sidebarSessionsEl.appendChild(btn);
    }
  }

  async function loadSidebarSessions(append) {
    if (state.sidebarPromise && !append) return state.sidebarPromise;
    if (state.sidebarPromise && append) await state.sidebarPromise;
    const run = (async () => {
      try {
        const qs = new URLSearchParams({ limit: '50' });
        if (state.sidebarFilters.harness) qs.set('harness', state.sidebarFilters.harness);
        if (state.sidebarFilters.member) qs.set('member', state.sidebarFilters.member);
        if (state.sidebarFilters.device) qs.set('device_label', state.sidebarFilters.device);
        if (append && state.sidebarCursor) qs.set('cursor', state.sidebarCursor);

        const page = await apiGet(`/api/sessions?${qs.toString()}`);
        if (append) {
          state.sidebarSessions.push(...(page.data || []));
        } else {
          state.sidebarSessions = page.data || [];
        }
        state.sidebarCursor = page.next_cursor || null;
        renderSidebarSessions();
      } catch (err) {
        if (!append) {
          sidebarSessionsEl.innerHTML = '';
          sidebarSessionsEl.appendChild(el('div', { class: 'sidebar-empty', text: `Offline: ${err.message}` }));
        }
      } finally {
        if (state.sidebarPromise === run) state.sidebarPromise = null;
      }
    })();
    state.sidebarPromise = run;
    return run;
  }

  function syncSidebarFilterIndicator() {
    const f = state.sidebarFilters;
    const any = Boolean(f.harness || f.member || f.device);
    sidebarFilterDot.hidden = !any;
    filterResetBtn.hidden = !any;
  }

  sidebarFiltersToggle.addEventListener('click', () => {
    const open = sidebarFiltersEl.hidden;
    sidebarFiltersEl.hidden = !open;
    sidebarFiltersToggle.setAttribute('aria-expanded', open ? 'true' : 'false');
  });

  for (const [sel, key] of [
    [filterHarnessSel, 'harness'],
    [filterMemberSel, 'member'],
    [filterDeviceSel, 'device'],
  ]) {
    sel.addEventListener('change', () => {
      state.sidebarFilters[key] = sel.value;
      syncSidebarFilterIndicator();
      state.sidebarPromise = null;
      loadSidebarSessions(false);
    });
  }

  filterResetBtn.addEventListener('click', () => {
    state.sidebarFilters = { harness: '', member: '', device: '' };
    filterHarnessSel.value = '';
    filterMemberSel.value = '';
    filterDeviceSel.value = '';
    syncSidebarFilterIndicator();
    state.sidebarPromise = null;
    loadSidebarSessions(false);
  });

  /* ---------- Views: Home & Search ---------- */
  async function renderHome(url, seq) {
    state.activeSessionId = null;
    updateSidebarActiveHighlight();
    closePopover();
    canvas.classList.add('is-home');
    topbarTitleWrap.innerHTML = '';
    topbarRight.innerHTML = '';

    const params = url.searchParams;
    const q = params.get('q') || '';
    const mode = params.get('mode') || 'hybrid';
    const sort = params.get('sort') || 'relevance';
    const includeTools = params.get('include_tools') === '1';

    document.title = q ? `${q} — SessionDB` : 'SessionDB';

    const input = el('input', {
      type: 'search',
      id: 'home-search-input',
      class: 'composer-input',
      value: q,
      placeholder: 'Search sessions, decisions, errors, commands…',
      autocomplete: 'off',
      spellcheck: 'false',
    });

    const modeSel = el('select', { class: 'composer-select', 'aria-label': 'Search mode' },
      el('option', { value: 'hybrid', selected: mode === 'hybrid', text: 'Hybrid' }),
      el('option', { value: 'keyword', selected: mode === 'keyword', text: 'Keyword' }),
      el('option', { value: 'semantic', selected: mode === 'semantic', text: 'Semantic' })
    );

    const sortSel = el('select', { class: 'composer-select', 'aria-label': 'Sort order' },
      el('option', { value: 'relevance', selected: sort === 'relevance', text: 'Relevance' }),
      el('option', { value: 'newest', selected: sort === 'newest', text: 'Newest' })
    );

    let toolsOn = includeTools;
    const toolsChip = el('button', {
      type: 'button',
      class: `composer-chip${toolsOn ? ' active' : ''}`,
      text: 'Include tools',
      onclick: () => {
        toolsOn = !toolsOn;
        toolsChip.classList.toggle('active', toolsOn);
        if (input.value.trim()) submitSearch();
      },
    });

    function submitSearch() {
      const query = input.value.trim();
      const next = new URLSearchParams();
      if (query) next.set('q', query);
      if (modeSel.value !== 'hybrid') next.set('mode', modeSel.value);
      if (sortSel.value !== 'relevance') next.set('sort', sortSel.value);
      if (toolsOn) next.set('include_tools', '1');
      const qs = next.toString();
      navigate(qs ? `/?${qs}` : '/');
    }

    modeSel.addEventListener('change', () => { if (input.value.trim()) submitSearch(); });
    sortSel.addEventListener('change', () => { if (input.value.trim()) submitSearch(); });

    const composerForm = el('form', {
      class: 'composer',
      onsubmit: (e) => { e.preventDefault(); submitSearch(); },
    },
      input,
      el('div', { class: 'composer-bar' },
        el('div', { class: 'composer-controls' },
          modeSel,
          sortSel,
          toolsChip,
          q ? el('button', { type: 'button', class: 'composer-chip', text: 'Clear', onclick: () => navigate('/') }) : null
        ),
        el('button', { type: 'submit', class: 'composer-submit', title: 'Search', 'aria-label': 'Search' }, svgSpan('', 'arrowUp'))
      )
    );

    const hero = el('section', { class: `home-hero${q ? ' has-query' : ''}` },
      q ? null : el('div', { class: 'home-greeting' },
        el('div', { class: 'home-logo' }, svgSpan('', 'sparkle')),
        el('h1', { text: 'SessionDB' }),
        el('p', { text: 'Search and read your synced Antigravity, Codex, Claude Code, and Pi sessions.' })
      ),
      composerForm
    );

    const lower = el('div', {});
    hero.appendChild(lower);

    app.innerHTML = '';
    app.appendChild(hero);
    canvas.scrollTop = 0;
    updateScrollIndicators();

    if (q) {
      await renderSearchResults(lower, { q, mode, sort, includeTools }, seq);
    } else {
      await renderHomeRecent(lower, seq);
      input.focus();
    }
  }

  async function renderHomeRecent(container, seq) {
    if (!state.sidebarSessions.length) {
      await loadSidebarSessions(false);
    }
    if (seq !== state.routeSeq) return;
    const recent = state.sidebarSessions.slice(0, 6);
    if (!recent.length) return;

    const grid = el('div', { class: 'recent-grid' },
      ...recent.map((s) => {
        const href = `/sessions/${s.id}`;
        return el('a', { class: 'recent-card', href, 'data-nav': href },
          el('div', { class: 'recent-card-title', text: cleanSessionTitle(s.title) }),
          el('div', { class: 'recent-card-meta' },
            el('span', { class: 'session-dot', 'data-harness': s.harness }),
            el('span', { text: s.harness }),
            el('span', { text: '·' }),
            el('span', { text: `${s.member || 'unattributed'} @ ${shortDevice(s.device_label)}` }),
            el('span', { text: '·' }),
            el('span', { text: formatRelativeShort(s.updated_at || s.started_at) })
          )
        );
      })
    );

    container.innerHTML = '';
    container.appendChild(
      el('div', { class: 'home-recent' },
        el('div', { class: 'section-label' },
          el('span', { text: 'Recent conversations' }),
          el('span', { text: 'Select any thread from the sidebar' })
        ),
        grid
      )
    );
  }

  function highlightExcerptHtml(excerpt, query) {
    const terms = String(query || '').trim().split(/\s+/).filter((t) => t.length >= 2 && !/^(AND|OR|NOT)$/i.test(t));
    let html = escapeHtml(excerpt || '');
    if (!terms.length) return html;
    const escaped = terms.map((t) => t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
    const re = new RegExp(`(${escaped.join('|')})`, 'gi');
    return html.replace(re, '<mark>$1</mark>');
  }

  async function renderSearchResults(container, filters, seq) {
    container.innerHTML = '';
    container.appendChild(el('div', { class: 'notice', text: 'Searching…' }));

    const list = el('div', { class: 'search-results' });
    const moreWrap = el('div', { class: 'load-more' });
    const metaSpan = el('span', {});
    let nextCursor = null;

    async function fetchPage(append) {
      const qs = new URLSearchParams({
        q: filters.q,
        mode: filters.mode,
        sort: filters.sort,
        limit: '20',
      });
      if (state.sidebarFilters.harness) qs.set('harness', state.sidebarFilters.harness);
      if (state.sidebarFilters.member) qs.set('member', state.sidebarFilters.member);
      if (state.sidebarFilters.device) qs.set('device_label', state.sidebarFilters.device);
      if (filters.includeTools) qs.set('include_tools', 'true');
      if (append && nextCursor) qs.set('cursor', nextCursor);

      const page = await apiGet(`/api/search?${qs.toString()}`);
      if (seq !== state.routeSeq) return;
      nextCursor = page.next_cursor || null;
      if (page.coverage) {
        metaSpan.textContent = `${page.coverage.keyword_ready_messages.toLocaleString()} indexed (${page.mode})`;
      }

      if (!append) {
        container.innerHTML = '';
        if (!page.data.length) {
          container.appendChild(el('div', { class: 'notice', text: `No matches found for "${filters.q}".` }));
          return;
        }
        container.appendChild(
          el('div', { class: 'section-label mt-20' },
            el('span', { text: 'Search results' }),
            metaSpan
          )
        );
        container.appendChild(list);
        container.appendChild(moreWrap);
      }

      for (const hit of page.data) {
        const href = hit.leaf_id && hit.leaf_id !== hit.message_id
          ? `/messages/${hit.message_id}?leaf=${hit.leaf_id}`
          : `/messages/${hit.message_id}`;
        const excerptNode = el('div', { class: 'search-hit-excerpt' });
        excerptNode.innerHTML = highlightExcerptHtml(hit.excerpt || '', filters.q);
        list.appendChild(
          el('a', { class: 'search-hit', href, 'data-nav': href },
            el('div', { class: 'search-hit-head' },
              el('span', { class: 'search-hit-title', text: cleanSessionTitle(hit.title) }),
              el('span', { class: 'hit-time', text: formatRelativeShort(hit.timestamp) })
            ),
            el('div', { class: 'search-hit-meta' },
              el('span', { class: 'session-dot', 'data-harness': hit.harness }),
              el('span', { text: hit.harness }),
              el('span', { text: '·' }),
              el('span', { text: hit.role }),
              hit.tool_name ? el('span', { class: 'mono', text: `(${hit.tool_name})` }) : null,
              el('span', { text: '·' }),
              el('span', { text: `${hit.member || 'unattributed'} @ ${shortDevice(hit.device_label)}` })
            ),
            excerptNode
          )
        );
      }

      moreWrap.innerHTML = '';
      if (nextCursor) {
        const btn = el('button', {
          type: 'button',
          class: 'pill-btn',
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

  /* ---------- View: Session / Message Conversation ---------- */
  async function renderThread(opts, seq) {
    closePopover();
    closeMobileSidebar();
    canvas.classList.remove('is-home');
    app.innerHTML = '';
    app.appendChild(el('div', { class: 'notice', text: 'Loading conversation…' }));

    let session = null;
    const anchorId = opts.messageId || null;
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
      topbarTitleWrap.innerHTML = '';
      topbarRight.innerHTML = '';
      app.innerHTML = '';
      app.appendChild(
        el('div', { class: 'notice notice-err' },
          el('div', { text: `Could not load ${opts.messageId ? 'message' : 'session'}: ${err.message}` }),
          el('div', { class: 'mt-12' },
            el('a', { class: 'pill-btn', href: '/', 'data-nav': '/', text: '← Back to Home' })
          )
        )
      );
      return;
    }

    state.activeSessionId = session.id;
    updateSidebarActiveHighlight();
    const displayTitle = cleanSessionTitle(session.title);
    document.title = `${displayTitle} — SessionDB`;

    // Load up to 5 pages (1,000 messages) so full sessions render completely on open.
    const messages = [];
    let nextCursor = null;
    let foundAnchor = !anchorId;
    let usedAroundFallback = false;

    try {
      const maxPages = anchorId ? 12 : 5;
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
        if (!nextCursor) break;
        if (anchorId && foundAnchor && messages.length >= 400) break;
      }
    } catch (err) {
      if (seq !== state.routeSeq) return;
      if (!aroundFallback) {
        app.innerHTML = '';
        app.appendChild(el('div', { class: 'notice notice-err', text: `Failed to load messages: ${err.message}` }));
        return;
      }
    }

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
      displayTitle,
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
    const { session, displayTitle, messages, anchorId, leafParam, branchOnly, branchChoices, usedAroundFallback } = ctx;
    let nextCursor = ctx.nextCursor;

    // Minimal Antigravity-style topbar header
    const metaBtn = el('button', {
      type: 'button',
      class: 'topbar-meta-btn',
      title: 'Session details',
      onclick: () => openSessionInfoPopover(metaBtn, session),
    },
      el('span', { class: 'session-dot', 'data-harness': session.harness }),
      el('span', { text: `${session.harness} · ${session.member || 'unattributed'} @ ${shortDevice(session.device_label)}` })
    );

    topbarTitleWrap.innerHTML = '';
    topbarTitleWrap.appendChild(el('h1', { class: 'topbar-title', title: displayTitle, text: displayTitle }));
    const dateIso = session.started_at || session.updated_at;
    const dateLabel = formatDate(dateIso);
    if (dateLabel) {
      topbarTitleWrap.appendChild(el('span', {
        class: 'topbar-date',
        title: formatTime(dateIso),
        text: dateLabel,
      }));
    }
    topbarTitleWrap.appendChild(metaBtn);

    const threadEl = el('div', { class: 'thread' });

    function applyViewPrefsToDom() {
      threadEl.querySelectorAll('details[data-activity-group="1"]').forEach((d) => {
        if (!d.querySelector('.is-anchor')) d.open = state.viewPrefs.expandActivity;
      });
      threadEl.querySelectorAll('details[data-kind="thought"]').forEach((d) => {
        if (!d.classList.contains('is-anchor')) d.open = state.viewPrefs.expandThoughts;
      });
      threadEl.querySelectorAll('details[data-harness-group="1"]').forEach((d) => {
        if (!d.querySelector('.is-anchor')) d.open = state.viewPrefs.showHarness;
      });
    }

    const menuBtn = el('button', {
      type: 'button',
      class: 'icon-btn',
      title: 'View options & actions',
      'aria-label': 'View options',
      onclick: () => openViewMenuPopover(menuBtn, session, anchorId, applyViewPrefsToDom),
    }, svgSpan('', 'more'));

    topbarRight.innerHTML = '';
    if (anchorId) {
      topbarRight.appendChild(
        el('button', {
          type: 'button',
          class: 'pill-btn pill-btn-primary',
          text: 'Jump to cited',
          onclick: () => scrollToAnchor(anchorId),
        })
      );
    }
    topbarRight.appendChild(
      el('button', {
        type: 'button',
        class: 'icon-btn',
        title: 'Copy link',
        'aria-label': 'Copy link',
        onclick: () => copyText(window.location.href, 'Copied link'),
      }, svgSpan('', 'link'))
    );
    topbarRight.appendChild(menuBtn);

    function renderItemsIntoThread(msgList) {
      threadEl.innerHTML = '';

      if (usedAroundFallback) {
        const fullHref = `/sessions/${session.id}`;
        threadEl.appendChild(
          el('div', { class: 'banner-bar' },
            el('span', { text: 'Large conversation — showing 50 messages around the cited message.' }),
            el('div', { class: 'banner-actions' },
              el('a', { class: 'pill-btn', href: fullHref, 'data-nav': fullHref, text: 'Open from start' })
            )
          )
        );
      }

      if (branchChoices.length || leafParam) {
        const actions = [];
        if (anchorId && leafParam) {
          const toggleHref = branchOnly
            ? `/messages/${anchorId}?leaf=${leafParam}`
            : `/messages/${anchorId}?leaf=${leafParam}&branch=1`;
          actions.push(el('a', {
            class: 'pill-btn',
            href: toggleHref,
            'data-nav': toggleHref,
            text: branchOnly ? 'Show full session' : 'Isolate cited branch',
          }));
        }
        for (const child of branchChoices) {
          const href = `/messages/${anchorId || child}?leaf=${child}&branch=1`;
          actions.push(el('a', { class: 'pill-btn mono', href, 'data-nav': href, text: `Branch ${child.slice(0, 8)}` }));
        }
        threadEl.appendChild(
          el('div', { class: 'banner-bar' },
            el('span', { text: branchOnly ? 'Viewing isolated branch' : 'Branched conversation' }),
            el('div', { class: 'banner-actions' }, ...actions)
          )
        );
      }

      const grouped = groupMessages(msgList, anchorId);
      for (const item of grouped) {
        if (item.type === 'harness_group') {
          threadEl.appendChild(renderHarnessGroup(item, anchorId));
        } else if (item.type === 'user') {
          for (const node of renderUserTurn(item)) threadEl.appendChild(node);
        } else if (item.type === 'assistant_turn') {
          threadEl.appendChild(renderAssistantTurn(item));
        }
      }
    }

    renderItemsIntoThread(messages);

    const moreWrap = el('div', { class: 'load-more' });
    function renderMoreBtn() {
      moreWrap.innerHTML = '';
      if (!nextCursor) return;
      const btn = el('button', {
        type: 'button',
        class: 'pill-btn',
        text: `Load more messages (${messages.length} of ${session.message_count})`,
        onclick: async () => {
          btn.disabled = true;
          btn.textContent = 'Loading…';
          try {
            const qs = new URLSearchParams({ limit: '200', cursor: nextCursor });
            if (branchOnly && leafParam) qs.set('leaf_id', leafParam);
            const page = await apiGet(`/api/sessions/${session.id}/messages?${qs.toString()}`);
            if (seq !== state.routeSeq) return;
            messages.push(...(page.data || []));
            nextCursor = page.next_cursor || null;
            renderItemsIntoThread(messages);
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
    app.appendChild(threadEl);
    app.appendChild(moreWrap);
    canvas.scrollTop = 0;

    if (anchorId) {
      requestAnimationFrame(() => scrollToAnchor(anchorId));
    }
    updateScrollIndicators();
  }

  function scrollToAnchor(anchorId) {
    const target = document.getElementById(`msg-${anchorId}`);
    if (!target) return;
    // Open any ancestor details so the cited node is visible
    let p = target.parentElement;
    while (p) {
      if (p.tagName === 'DETAILS') p.open = true;
      p = p.parentElement;
    }
    if (target.tagName === 'DETAILS') target.open = true;
    target.scrollIntoView({ behavior: 'smooth', block: 'center' });
  }

  function openSessionInfoPopover(anchorBtn, session) {
    const rows = [
      ['Harness', session.harness],
      ['Source', `${session.member || 'unattributed'} @ ${session.device_label || 'unknown'}`],
      ['Messages', session.message_count.toLocaleString()],
      session.started_at ? ['Started', formatTime(session.started_at)] : null,
      session.updated_at ? ['Updated', formatTime(session.updated_at)] : null,
      session.recorded_cwd ? ['Working dir', session.recorded_cwd, true] : null,
      ['Session ID', session.id, true],
      session.native_session_id ? ['Native ID', session.native_session_id, true] : null,
    ].filter(Boolean);

    const kv = el('div', { class: 'popover-kv' },
      ...rows.map(([k, v, isMono]) =>
        el('div', { class: 'popover-row' },
          el('span', { class: 'popover-k', text: k }),
          el('span', { class: `popover-v${isMono ? ' mono' : ''}`, text: v })
        )
      )
    );

    const nodes = [kv];
    const rels = (session.relations || []).filter((r) => r.session_id);
    if (rels.length) {
      nodes.push(el('div', { class: 'popover-divider' }));
      for (const r of rels) {
        const href = `/sessions/${r.session_id}`;
        nodes.push(
          el('a', {
            class: 'popover-item',
            href,
            'data-nav': href,
            onclick: closePopover,
          },
            el('span', { text: `Related (${r.relation_type})` }),
            el('span', { class: 'mono', text: r.session_id.slice(0, 8) })
          )
        );
      }
    }
    openPopover(anchorBtn, nodes);
  }

  function openViewMenuPopover(anchorBtn, session, anchorId, applyFn) {
    const cliCmd = anchorId
      ? `sessiondb messages show ${anchorId} -C 2`
      : `sessiondb sessions show ${session.id}`;

    function makeToggle(label, key) {
      return el('button', {
        type: 'button',
        class: 'popover-item',
        onclick: () => {
          state.viewPrefs[key] = !state.viewPrefs[key];
          applyFn();
          openViewMenuPopover(anchorBtn, session, anchorId, applyFn);
        },
      },
        el('span', { text: label }),
        el('span', { class: `toggle-pill${state.viewPrefs[key] ? ' on' : ''}`, text: state.viewPrefs[key] ? 'On' : 'Off' })
      );
    }

    openPopover(anchorBtn, [
      makeToggle('Expand tool activity', 'expandActivity'),
      makeToggle('Expand thoughts', 'expandThoughts'),
      makeToggle('Show system prompts', 'showHarness'),
      el('div', { class: 'popover-divider' }),
      el('button', {
        type: 'button',
        class: 'popover-item',
        onclick: () => { copyText(window.location.href, 'Copied link'); closePopover(); },
      }, el('span', { text: 'Copy viewer URL' }), svgSpan('', 'link')),
      el('button', {
        type: 'button',
        class: 'popover-item',
        onclick: () => { copyText(cliCmd, 'Copied CLI command'); closePopover(); },
      }, el('span', { text: 'Copy CLI command' }), svgSpan('', 'terminal')),
    ]);
  }

  /* ---------- Scroll Indicators ---------- */
  function updateScrollIndicators() {
    topbar.classList.toggle('scrolled', canvas.scrollTop > 8);
    const distFromBottom = canvas.scrollHeight - canvas.scrollTop - canvas.clientHeight;
    scrollBottomBtn.hidden = !state.activeSessionId || distFromBottom < 260;
  }
  canvas.addEventListener('scroll', updateScrollIndicators, { passive: true });
  scrollBottomBtn.addEventListener('click', () => {
    canvas.scrollTo({ top: canvas.scrollHeight, behavior: 'smooth' });
  });

  /* ---------- Topical Docs Views ---------- */
  function docKindLabel(kind) {
    if (kind === 'cross_cutting') return 'Cross-cutting';
    if (kind === 'manual') return 'Manual';
    return 'Domain';
  }

  function stripDocLeadHeader(bodyMd) {
    const lines = String(bodyMd || '').replace(/\r\n/g, '\n').split('\n');
    let i = 0;
    while (i < lines.length && !lines[i].trim()) i++;
    if (i < lines.length && /^#\s+/.test(lines[i])) {
      i++;
      while (i < lines.length && !lines[i].trim()) i++;
    }
    if (i < lines.length && /^\*\*Scope:\*\*/i.test(lines[i].trim())) {
      while (i < lines.length && lines[i].trim()) i++;
      while (i < lines.length && !lines[i].trim()) i++;
    }
    return lines.slice(i).join('\n');
  }

  async function renderDocsIndex(url, seq) {
    state.activeSessionId = null;
    state.activeRoute = 'docs';
    updateSidebarActiveHighlight();
    closeMobileSidebar();

    let queryText = url.searchParams.get('q') || '';
    let activeKind = url.searchParams.get('kind') || '';

    topbarTitleWrap.innerHTML = '';
    topbarTitleWrap.appendChild(el('h1', { class: 'topbar-title', text: 'Docs' }));
    topbarRight.innerHTML = '';

    const searchInput = el('input', {
      type: 'search',
      class: 'docs-search-input',
      placeholder: 'Filter docs…',
      value: queryText,
      'aria-label': 'Filter docs',
    });
    const kindTabs = el('div', { class: 'docs-kind-tabs', role: 'tablist', 'aria-label': 'Filter by kind' });
    const listWrap = el('div', { class: 'docs-grid' },
      el('div', { class: 'sidebar-empty', text: 'Loading docs…' })
    );

    const searchWrap = el('div', { class: 'docs-search-wrap' },
      el('span', { class: 'docs-search-icon', 'aria-hidden': 'true' }),
      searchInput,
    );
    searchWrap.firstChild.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>';

    const pageEl = el('div', { class: 'docs-page' },
      el('div', { class: 'docs-toolbar' }, searchWrap, kindTabs),
      listWrap,
    );

    app.innerHTML = '';
    app.appendChild(pageEl);
    canvas.scrollTop = 0;
    updateScrollIndicators();

    let allDocs = [];

    function renderKindTabs() {
      kindTabs.innerHTML = '';
      const kinds = [
        { value: '', label: 'All' },
        { value: 'domain', label: 'Domain' },
        { value: 'cross_cutting', label: 'Cross-cutting' },
      ];
      if (allDocs.some((d) => d.kind === 'manual')) {
        kinds.push({ value: 'manual', label: 'Manual' });
      }
      for (const k of kinds) {
        kindTabs.appendChild(el('button', {
          type: 'button',
          role: 'tab',
          'aria-selected': activeKind === k.value ? 'true' : 'false',
          class: `docs-kind-tab${activeKind === k.value ? ' active' : ''}`,
          text: k.label,
          onclick: () => {
            activeKind = k.value;
            renderKindTabs();
            renderFilteredDocs();
          },
        }));
      }
    }

    function renderFilteredDocs() {
      listWrap.innerHTML = '';
      const q = queryText.trim().toLowerCase();
      const filtered = allDocs.filter((d) => {
        if (activeKind && d.kind !== activeKind) return false;
        if (!q) return true;
        return (
          (d.title || '').toLowerCase().includes(q) ||
          (d.scope || '').toLowerCase().includes(q) ||
          (d.slug || '').toLowerCase().includes(q)
        );
      });

      if (!allDocs.length) {
        listWrap.appendChild(el('div', { class: 'docs-empty-card' },
          el('p', { text: 'No topical documents yet.' }),
          el('p', { class: 'muted-empty', text: 'Enable [reflection] in server.toml or run `sessiondb reflection run --mode bootstrap --wait`.' }),
        ));
        return;
      }

      if (!filtered.length) {
        listWrap.appendChild(el('div', { class: 'docs-empty-card', text: 'No matching documents.' }));
        return;
      }

      for (const d of filtered) {
        const href = `/docs/${d.slug}`;
        const linkCount = (d.links_to || []).length;
        const backlinkCount = (d.referenced_by || []).length;
        const metaParts = [`${d.session_count} ${d.session_count === 1 ? 'session' : 'sessions'}`];
        if (linkCount) metaParts.push(`${linkCount} ${linkCount === 1 ? 'link' : 'links'}`);
        if (backlinkCount) metaParts.push(`${backlinkCount} ${backlinkCount === 1 ? 'backlink' : 'backlinks'}`);

        const right = el('span', { class: 'doc-card-right' });
        if (d.kind !== 'domain') {
          right.appendChild(el('span', { class: `doc-badge doc-kind-${d.kind}`, text: docKindLabel(d.kind) }));
        }
        right.appendChild(el('span', { class: 'doc-card-time', text: formatRelativeShort(d.updated_at) || formatTime(d.updated_at) }));

        const metaRow = el('div', { class: 'doc-card-meta' });
        metaParts.forEach((part, idx) => {
          if (idx > 0) metaRow.appendChild(el('span', { class: 'doc-meta-dot', text: '·' }));
          metaRow.appendChild(el('span', { text: part }));
        });

        listWrap.appendChild(
          el('a', { class: 'doc-card', href, 'data-nav': href },
            el('div', { class: 'doc-card-top' },
              el('span', { class: 'doc-card-title', text: d.title }),
              right,
            ),
            d.scope ? el('p', { class: 'doc-card-scope', text: d.scope }) : null,
            metaRow,
          )
        );
      }
    }

    searchInput.addEventListener('input', () => {
      queryText = searchInput.value;
      renderFilteredDocs();
    });

    try {
      const [docsRes, runsRes] = await Promise.all([
        apiGet('/api/docs?limit=100'),
        apiGet('/api/reflection/runs?limit=1').catch(() => ({ data: [] })),
      ]);
      if (seq !== state.routeSeq) return;

      allDocs = docsRes.data || [];
      const latest = (runsRes.data || [])[0];
      topbarRight.innerHTML = '';
      if (latest && (latest.status === 'running' || latest.status === 'failed')) {
        topbarRight.appendChild(el('span', {
          class: `doc-badge doc-status-${latest.status}`,
          text: `${latest.mode} · ${latest.status}`,
        }));
      } else if (allDocs.length) {
        const updated = latest ? formatRelativeShort(latest.finished_at || latest.started_at) : null;
        const caption = updated
          ? `${allDocs.length} docs · updated ${updated} ago`
          : `${allDocs.length} ${allDocs.length === 1 ? 'doc' : 'docs'}`;
        topbarRight.appendChild(el('span', { class: 'docs-status-text', text: caption }));
      }

      renderKindTabs();
      renderFilteredDocs();
    } catch (err) {
      if (seq !== state.routeSeq) return;
      listWrap.innerHTML = '';
      listWrap.appendChild(el('div', { class: 'docs-empty-card', text: err.message }));
    }
  }

  async function renderDocDetail(slug, seq) {
    state.activeSessionId = null;
    state.activeRoute = 'docs';
    updateSidebarActiveHighlight();
    closeMobileSidebar();

    topbarTitleWrap.innerHTML = '';
    topbarTitleWrap.appendChild(el('a', { class: 'topbar-back', href: '/docs', 'data-nav': '/docs', text: 'Docs' }));
    topbarTitleWrap.appendChild(el('span', { class: 'topbar-sep', text: '/' }));
    topbarTitleWrap.appendChild(el('h1', { class: 'topbar-title', text: slug }));
    topbarRight.innerHTML = '';

    app.innerHTML = '';
    app.appendChild(el('div', { class: 'sidebar-empty', text: `Loading ${slug}…` }));

    try {
      const [doc, revPage] = await Promise.all([
        apiGet(`/api/docs/${encodeURIComponent(slug)}`),
        apiGet(`/api/docs/${encodeURIComponent(slug)}/revisions?limit=25`).catch(() => ({ data: [] })),
      ]);
      if (seq !== state.routeSeq) return;

      topbarTitleWrap.innerHTML = '';
      topbarTitleWrap.appendChild(el('a', { class: 'topbar-back', href: '/docs', 'data-nav': '/docs', text: 'Docs' }));
      topbarTitleWrap.appendChild(el('span', { class: 'topbar-sep', text: '/' }));
      topbarTitleWrap.appendChild(el('h1', { class: 'topbar-title', title: doc.title, text: doc.title }));

      topbarRight.innerHTML = '';
      topbarRight.appendChild(el('button', {
        type: 'button',
        class: 'icon-btn',
        title: 'Copy CLI command',
        onclick: () => copyText(`sessiondb docs show ${doc.slug}`, 'Copied CLI command'),
      }, svgSpan('', 'terminal')));
      topbarRight.appendChild(el('button', {
        type: 'button',
        class: 'icon-btn',
        title: 'Copy viewer link',
        onclick: () => copyText(window.location.href, 'Copied link'),
      }, svgSpan('', 'link')));

      const slugTitles = {};
      for (const r of [...(doc.links_to || []), ...(doc.referenced_by || [])]) {
        slugTitles[r.slug] = r.title;
      }

      const metaItems = [];
      if (doc.kind !== 'domain') {
        metaItems.push(el('span', { class: `doc-badge doc-kind-${doc.kind}`, text: docKindLabel(doc.kind) }));
      }
      metaItems.push(el('span', { text: `${doc.session_count} ${doc.session_count === 1 ? 'session' : 'sessions'}` }));
      metaItems.push(el('span', { class: 'doc-meta-dot', text: '·' }));
      metaItems.push(el('span', { text: `Updated ${formatTime(doc.updated_at)}` }));
      metaItems.push(el('span', { class: 'doc-meta-dot', text: '·' }));
      metaItems.push(el('span', { text: `v${doc.version}` }));

      const article = el('article', { class: 'doc-article' });
      article.appendChild(el('header', { class: 'doc-header' },
        el('h1', { class: 'doc-title', text: doc.title }),
        doc.scope ? el('p', { class: 'doc-lead', text: doc.scope }) : null,
        el('div', { class: 'doc-meta-strip' }, ...metaItems),
      ));

      const bodyText = stripDocLeadHeader(doc.body_md);
      article.appendChild(renderMarkdownNode(bodyText, slugTitles));

      const footerSections = [];
      const hasRelatedSection = /^##\s+Related Topics\b/im.test(bodyText);
      if (!hasRelatedSection && (doc.links_to || []).length) {
        footerSections.push(el('div', { class: 'doc-graph-group' },
          el('div', { class: 'doc-graph-label', text: 'Links to' }),
          el('div', { class: 'doc-pill-row' },
            ...doc.links_to.map((r) => el('a', {
              class: 'doc-ref-chip',
              href: `/docs/${r.slug}`,
              'data-nav': `/docs/${r.slug}`,
              text: r.title,
            }))
          ),
        ));
      }
      if ((doc.referenced_by || []).length) {
        footerSections.push(el('div', { class: 'doc-graph-group' },
          el('div', { class: 'doc-graph-label', text: 'Referenced by' }),
          el('div', { class: 'doc-pill-row' },
            ...doc.referenced_by.map((r) => el('a', {
              class: 'doc-ref-chip',
              href: `/docs/${r.slug}`,
              'data-nav': `/docs/${r.slug}`,
              text: r.title,
            }))
          ),
        ));
      }

      const revs = revPage.data || [];
      if (revs.length) {
        const revList = el('div', { class: 'doc-rev-list' },
          ...revs.map((r) => el('div', { class: 'doc-rev-row' },
            el('span', { class: 'mono', text: `v${r.version}` }),
            el('span', { class: 'doc-badge', text: r.trigger_kind }),
            el('span', { class: 'doc-rev-note', text: r.change_note || '(no note)' }),
            el('span', { class: 'hit-time', text: formatTime(r.created_at) }),
          ))
        );
        footerSections.push(el('details', { class: 'doc-revisions-panel' },
          el('summary', {},
            svgSpan('chev', 'chevron'),
            el('span', { text: `History (${revs.length})` }),
          ),
          revList,
        ));
      }

      if (footerSections.length) {
        article.appendChild(el('footer', { class: 'doc-footer' }, ...footerSections));
      }

      app.innerHTML = '';
      app.appendChild(article);
      canvas.scrollTop = 0;
      updateScrollIndicators();
    } catch (err) {
      if (seq !== state.routeSeq) return;
      app.innerHTML = '';
      app.appendChild(el('div', { class: 'docs-empty-card', text: `Could not load document "${slug}": ${err.message}` }));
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
      state.activeRoute = 'session';
      renderThread({
        messageId: msgMatch[1],
        leafId: url.searchParams.get('leaf') || null,
        branchOnly: url.searchParams.get('branch') === '1',
      }, seq);
      return;
    }

    const sessMatch = path.match(/^\/sessions\/([0-9a-f-]{36})\/?$/i);
    if (sessMatch) {
      state.activeRoute = 'session';
      renderThread({
        sessionId: sessMatch[1],
        leafId: url.searchParams.get('leaf') || null,
        branchOnly: url.searchParams.get('branch') === '1',
      }, seq);
      return;
    }

    const docsMatch = path.match(/^\/docs\/([a-z0-9][a-z0-9-]*)\/?$/i);
    if (docsMatch) {
      renderDocDetail(docsMatch[1].toLowerCase(), seq);
      return;
    }

    if (path === '/docs' || path === '/docs/') {
      renderDocsIndex(url, seq);
      return;
    }

    state.activeRoute = 'home';
    renderHome(url, seq);
  }

  /* ---------- Global Click & Keyboard Shortcuts ---------- */
  document.addEventListener('click', (e) => {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const link = e.target.closest('a[data-nav]');
    if (!link) return;
    e.preventDefault();
    navigate(link.getAttribute('data-nav'));
  });

  document.addEventListener('keydown', (e) => {
    const tag = document.activeElement?.tagName;
    const typing = tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT';

    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      navigate('/');
      requestAnimationFrame(() => document.getElementById('home-search-input')?.focus());
      return;
    }
    if ((e.metaKey || e.ctrlKey) && e.key === '\\') {
      e.preventDefault();
      const collapsed = isMobile()
        ? shell.classList.contains('sidebar-mobile-open')
        : !shell.classList.contains('sidebar-collapsed');
      setSidebarCollapsed(collapsed);
      return;
    }
    if (e.key === '/' && !typing && !e.metaKey && !e.ctrlKey && !e.altKey) {
      e.preventDefault();
      const homeInput = document.getElementById('home-search-input');
      if (homeInput) {
        homeInput.focus();
        homeInput.select();
      } else {
        navigate('/');
        requestAnimationFrame(() => document.getElementById('home-search-input')?.focus());
      }
      return;
    }
    if (e.key === 'Escape') {
      closePopover();
      closeMobileSidebar();
      if (typing) document.activeElement.blur();
    }
  });

  window.addEventListener('popstate', route);

  /* ---------- Boot ---------- */
  loadStatus();
  ensureSources();
  loadSidebarSessions(false);
  route();
})();
