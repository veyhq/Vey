/*
Vey YouTube Music bookmarklet body.
The Rust side wraps this in:
  javascript:(async()=>{const VEY_PORT=...,VEY_CODE="..."; ... })()

It runs inside the music.youtube.com page. Same-origin XHRs made from that
page are sent by the browser with the full cookie jar, including HttpOnly
session cookies, while the Authorization: SAPISIDHASH header is derived from
the JS-visible SAPISID/__Secure-3PAPISID cookie. The script never reads
HttpOnly cookies; it only exports the data the page's own session can fetch.
*/
const cfg = (window.ytcfg && (window.ytcfg.data_ || {})) || {};
const get = (key) => (window.ytcfg && typeof window.ytcfg.get === "function" ? window.ytcfg.get(key) : cfg[key]);
const VEY_ORIGIN = "https://music.youtube.com";
const base = "http://127.0.0.1:" + VEY_PORT;

if (location.origin !== VEY_ORIGIN) {
  alert("Vey: open this bookmarklet on music.youtube.com.");
  return;
}

const panel = document.createElement("div");
panel.style.cssText =
  "position:fixed;right:16px;bottom:16px;z-index:2147483647;background:#161412;color:#fff;" +
  "font:13px/1.4 system-ui,-apple-system,sans-serif;padding:10px 14px;border-radius:10px;" +
  "box-shadow:0 8px 28px rgba(0,0,0,.4);max-width:340px;display:flex;gap:10px;align-items:center";
const label = document.createElement("span");
label.textContent = "Vey: connecting to YouTube Music…";
const cancel = document.createElement("button");
cancel.textContent = "Cancel";
cancel.style.cssText = "background:#3a3530;color:#fff;border:0;border-radius:6px;padding:4px 8px;cursor:pointer;font:inherit";
panel.appendChild(label);
panel.appendChild(cancel);
document.documentElement.appendChild(panel);
let cancelled = false;
cancel.onclick = () => {
  cancelled = true;
  label.textContent = "Vey: cancelling…";
};
const progress = (text) => {
  if (!cancelled) label.textContent = "Vey: " + text;
};

try {
  const loggedIn = get("LOGGED_IN");
  if (loggedIn === false) {
    alert("Vey: sign in to YouTube Music in this browser first, then click the bookmarklet again.");
    panel.remove();
    return;
  }

  const cookies = document.cookie
    .split(";")
    .map((part) => part.trim())
    .filter(Boolean)
    .map((part) => {
      const at = part.indexOf("=");
      return at > 0 ? { name: part.slice(0, at), value: part.slice(at + 1) } : null;
    })
    .filter(Boolean);

  // The YouTube Music web client signs its InnerTube calls with a
  // SAPISIDHASH header built from the JS-visible __Secure-3PAPISID/SAPISID
  // cookie. Without it YouTube ignores the browser session and answers with
  // signed-out ("Sign in") pages even though cookies were sent.
  async function sapisidAuth() {
    const pick = (name) => {
      const found = cookies.find((item) => item.name === name);
      return found ? found.value : null;
    };
    const sapisid = pick("__Secure-3PAPISID") || pick("SAPISID");
    if (!sapisid) return null;
    const ts = Math.floor(Date.now() / 1000);
    const input = ts + " " + sapisid + " " + VEY_ORIGIN;
    try {
      const digest = await crypto.subtle.digest("SHA-1", new TextEncoder().encode(input));
      const hex = Array.from(new Uint8Array(digest))
        .map((byte) => byte.toString(16).padStart(2, "0"))
        .join("");
      return "SAPISIDHASH " + ts + "_" + hex;
    } catch (error) {
      return null;
    }
  }

  const authorization = await sapisidAuth();
  if (!authorization) {
    progress("no visible SAPISID cookie");
    alert("Vey: the browser did not expose a SAPISID cookie. Sign in to music.youtube.com and try again.");
    panel.remove();
    return;
  }

  const storage = {};
  try {
    for (let index = 0; index < localStorage.length; index++) {
      const key = localStorage.key(index);
      if (!key || !/(token|auth|session|login|account)/i.test(key)) continue;
      const value = localStorage.getItem(key);
      if (value && value.length <= 65536) storage[key] = value;
    }
  } catch (error) {}

  const rawContext = get("INNERTUBE_CONTEXT") || cfg.INNERTUBE_CONTEXT || {};
  const context = JSON.parse(JSON.stringify(rawContext && typeof rawContext === "object" ? rawContext : {}));
  context.client = context.client || {};
  if (!context.client.clientName) context.client.clientName = "WEB_REMIX";
  if (!context.client.clientVersion) {
    context.client.clientVersion = "1." + new Date().toISOString().slice(0, 10).replace(/-/g, "") + ".01.00";
  }
  if (!context.client.hl) context.client.hl = (navigator.language || "en").split("-")[0];
  const visitorData = get("VISITOR_DATA") || context.client.visitorData || null;
  if (visitorData && !context.client.visitorData) context.client.visitorData = visitorData;
  if (!context.user) context.user = {};

  const apiKey = get("INNERTUBE_API_KEY") || cfg.INNERTUBE_API_KEY || "AIzaSyC9XL3ZjWddXya6X74dJoCTL-WEYFDNX30";
  const pageId = get("DELEGATED_SESSION_ID") || null;
  const headers = {
    "content-type": "application/json",
    "X-Youtube-Client-Name": String(get("INNERTUBE_CONTEXT_CLIENT_NAME") || 67),
    "X-Youtube-Client-Version": context.client.clientVersion,
    "X-Goog-Api-Format-Version": "2",
    "X-Goog-AuthUser": String(get("SESSION_INDEX") || 0),
    "X-Origin": VEY_ORIGIN,
    "Authorization": authorization,
  };
  if (visitorData) headers["X-Goog-Visitor-Id"] = visitorData;
  if (pageId) headers["X-Goog-PageId"] = pageId;

  // Capture our own InnerTube calls (status, header names, truncated body)
  // for the text-free diagnostics written by Vey. Never sends header values.
  const captured = [];
  const originalOpen = XMLHttpRequest.prototype.open;
  const originalSetHeader = XMLHttpRequest.prototype.setRequestHeader;
  const originalSend = XMLHttpRequest.prototype.send;

  XMLHttpRequest.prototype.open = function (method, url) {
    this._veyCapture = { method: String(method || "GET"), url: String(url || ""), headers: {} };
    return originalOpen.apply(this, arguments);
  };
  XMLHttpRequest.prototype.setRequestHeader = function (name, value) {
    if (this._veyCapture) this._veyCapture.headers[String(name).toLowerCase()] = true;
    return originalSetHeader.apply(this, arguments);
  };
  XMLHttpRequest.prototype.send = function (body) {
    const capture = this._veyCapture;
    if (capture && capture.url.includes("/youtubei/v1/")) {
      capture.body = typeof body === "string" ? body.slice(0, 4096) : null;
      this.addEventListener("loadend", () => {
        try {
          capture.status = this.status;
          capture.response = (this.responseType === "" || this.responseType === "text")
            ? String(this.responseText || "").slice(0, 4096)
            : "";
        } catch (error) {
          capture.response = "";
        }
        if (captured.length < 24) captured.push(capture);
      });
    }
    return originalSend.apply(this, arguments);
  };

  function xhr(endpoint, body) {
    return new Promise((resolve, reject) => {
      const req = new XMLHttpRequest();
      req.open(
        "POST",
        "/youtubei/v1/" + endpoint + "?prettyPrint=false&alt=json&key=" + encodeURIComponent(apiKey),
        true
      );
      req.withCredentials = true;
      req.timeout = 30000;
      for (const [name, value] of Object.entries(headers)) req.setRequestHeader(name, value);
      req.onload = () => {
        if (req.status >= 200 && req.status < 300) {
          try {
            resolve(JSON.parse(req.responseText));
          } catch (error) {
            reject(new Error(endpoint + " invalid JSON"));
          }
        } else {
          reject(new Error(endpoint + " HTTP " + req.status));
        }
      };
      req.onerror = () => reject(new Error(endpoint + " network error"));
      req.ontimeout = () => reject(new Error(endpoint + " timeout"));
      req.send(JSON.stringify(Object.assign({ context }, body)));
    });
  }

  function tokens(value, out) {
    if (!value || typeof value !== "object") return out;
    if (Array.isArray(value)) {
      value.forEach((item) => tokens(item, out));
      return out;
    }
    if (value.continuationCommand && typeof value.continuationCommand.token === "string") {
      out.add(value.continuationCommand.token);
    }
    if (value.nextContinuationData && typeof value.nextContinuationData.continuation === "string") {
      out.add(value.nextContinuationData.continuation);
    }
    for (const key in value) tokens(value[key], out);
    return out;
  }

  async function more(first, onPage) {
    const pages = [first];
    const queue = Array.from(tokens(first, new Set()));
    const seen = new Set(queue);
    for (let page = 0; page < 100 && queue.length && !cancelled; page++) {
      const json = await xhr("browse", { continuation: queue.shift() });
      pages.push(json);
      if (onPage) onPage(pages.length);
      for (const next of tokens(json, new Set())) {
        if (!seen.has(next)) {
          seen.add(next);
          queue.push(next);
        }
      }
    }
    return pages;
  }

  function browseIds(value, out) {
    if (!value || typeof value !== "object") return out;
    if (Array.isArray(value)) {
      value.forEach((item) => browseIds(item, out));
      return out;
    }
    if (
      value.browseEndpoint &&
      typeof value.browseEndpoint.browseId === "string" &&
      value.browseEndpoint.browseId.startsWith("VL")
    ) {
      out.add(value.browseEndpoint.browseId);
    }
    for (const key in value) browseIds(value[key], out);
    return out;
  }

  const payload = {
    code: VEY_CODE,
    origin: location.origin,
    collectedAt: Date.now(),
    cookies,
    storage,
    ytcfg: {
      visitorData: visitorData || null,
      pageId: pageId || null,
      sessionIndex: Number(get("SESSION_INDEX") || 0),
      loggedIn: loggedIn !== false,
    },
    account: null,
    accountError: null,
    library: [],
  };

  progress("reading account…");
  try {
    payload.account = await xhr("account/account_menu", {});
  } catch (error) {
    payload.accountError = String(error);
  }

  const categories = [
    ["liked", "VLLM", "liked songs"],
    ["playlists", "FEmusic_liked_playlists", "playlists"],
    ["songs", "FEmusic_library_privately_owned_tracks", "library songs"],
    ["library", "FEmusic_library_landing", "library"],
    ["albums", "FEmusic_library_privately_owned_releases", "albums"],
    ["artists", "FEmusic_library_privately_owned_artists", "artists"],
  ];

  for (const [kind, browseId, title] of categories) {
    if (cancelled) break;
    progress("exporting " + title + "…");
    try {
      const first = await xhr("browse", { browseId });
      const pages = await more(first, (count) => progress("exporting " + title + " · page " + count));
      payload.library.push({ kind, browseId, pages });
    } catch (error) {
      payload.library.push({ kind, browseId, error: String(error) });
    }
  }

  const playlistIds = new Set();
  for (const entry of payload.library) {
    if ((entry.kind === "playlists" || entry.kind === "library") && entry.pages) {
      entry.pages.forEach((page) => browseIds(page, playlistIds));
    }
  }

  let index = 0;
  for (const browseId of playlistIds) {
    if (cancelled) break;
    if (browseId === "VLLM") continue;
    index += 1;
    progress("exporting playlist " + index + "/" + playlistIds.size + "…");
    try {
      const first = await xhr("browse", { browseId });
      payload.library.push({ kind: "playlist", browseId, pages: await more(first) });
    } catch (error) {
      payload.library.push({ kind: "playlist", browseId, error: String(error) });
    }
  }

  if (cancelled) {
    label.textContent = "Vey: export cancelled";
    return;
  }

  // Structural diagnostics only: header names, never header values.
  payload.capturedRequests = captured.map((item) => ({
    method: item.method,
    url: item.url,
    status: item.status || 0,
    headerNames: Object.keys(item.headers || {}),
    requestBody: item.body ? item.body.slice(0, 1200) : null,
    response: item.response ? item.response.slice(0, 1200) : null,
  }));

  progress("sending library to Vey…");
  const response = await fetch(base + "/ytm", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(payload),
  });
  if (!response.ok) throw new Error("Vey HTTP " + response.status);
  label.textContent = "Vey: library sent";
  cancel.remove();
  setTimeout(() => panel.remove(), 5000);
  alert("Vey: YouTube Music library sent. Return to Vey.");
} catch (error) {
  const message = String((error && error.message) || error).slice(0, 200);
  label.textContent = "Vey: export failed";
  cancel.textContent = "Close";
  cancel.onclick = () => panel.remove();
  alert("Vey: YouTube Music export failed: " + message);
}
