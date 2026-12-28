//! The 弈客 web window (`BrowserFrame` with `isYike`): one native window holding the local toolbar
//! webview and the remote 弈客 page, the page's bridge plugin and the scripts injected into it.
//!
//! Bridge: the remote page can call only `plugin:yike-page|report` (capabilities/yike-page.json);
//! [`report`] admits it only from the `yike-page` webview at a 弈客 address and passes bounded,
//! typed [`PageReport`]s to the workbench.

use std::fmt::Write as _;
use std::sync::Mutex;

use lizzie_core::api::{ApiError, ErrorKind, OnlineJob, PageReport};
use lizzie_core::online::url::is_yike_address;
use lizzie_core::settings::WindowPlacement;
use serde::Deserialize;
use tauri::plugin::TauriPlugin;
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::{
    AppHandle, Emitter, EventTarget, LogicalPosition, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Url,
    Webview, WebviewUrl, Window, WindowEvent, Wry,
};
use tauri_plugin_opener::OpenerExt;

use crate::appearance::Grounded;
use crate::storage::WebviewData;
use crate::{normal_bounds, publish, Shared, State};

/// The 弈客 web window.
pub const BROWSER: &str = "yike-browser";
/// Its toolbar (后退, address, 加载, 停止同步; BF 392-435).
const BAR: &str = "yike-bar";
/// Its remote 弈客 page.
pub(crate) const PAGE: &str = "yike-page";
/// Platform → `yike-bar`: `{ url }` whenever the page address changes.
const ADDRESS_EVENT: &str = "yike-browser-address";
/// The toolbar webview: the window bar (the title bar, chrome/windowBar.ts, `--ds-bar-h`: 30 px
/// on macOS, 32 px elsewhere) over the 34 px strip of 后退, address, 加载 and 停止同步.
const BAR_HEIGHT: f64 = if cfg!(target_os = "macos") { 30.0 } else { 32.0 } + 34.0;
/// Java `body.substring(0,500000)` (BF 1123).
const MAX_BODY_CHARS: usize = 500_000;
/// Addresses, tags and messages.
const MAX_TEXT: usize = 4096;

/// The page's last reported address and the 对局室 poller to (re)install (BF
/// `pendingYikeRoomId` / `pendingYikeIntervalMs`).
#[derive(Default)]
struct PageState {
    address: Mutex<String>,
    poller: Mutex<Option<(u64, u64)>>,
}

/// The inline `yike-page` plugin (build.rs `InlinedPlugin`) with its one command.
pub fn plugin() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::new("yike-page")
        .invoke_handler(tauri::generate_handler![report])
        .setup(|app, _| {
            app.manage(PageState::default());
            Ok(())
        })
        .build()
}

fn page_url(text: &str) -> Option<Url> {
    Url::parse(text.trim()).ok().filter(is_yike_address)
}

/// What the page may report (`{ kind: "address" | "unite" | "board", … }`); anything else fails
/// to deserialize and is dropped.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Report {
    Address {
        url: String,
    },
    Unite {
        room: u64,
        tag: String,
        #[serde(default)]
        status: u16,
        #[serde(default)]
        body: String,
        #[serde(default)]
        message: String,
    },
    Board {
        url: String,
        #[serde(default)]
        board: serde_json::Value,
    },
}

/// The page bridge (Java `cefQuery` `yikeUnite:` in BF 157-171, plus address reports). `sent`: when
/// the page sent it (ms); calls run side by side and may get here in another order.
#[tauri::command]
async fn report(app: AppHandle, webview: Webview, report: Report, sent: f64) {
    if webview.label() != PAGE || !webview.url().is_ok_and(|url| is_yike_address(&url)) {
        return;
    }
    match report {
        Report::Address { url } => {
            if let Some(url) = reported_url(&url) {
                page_report(&app, PageReport::Address { url }, sent);
            }
        }
        Report::Unite { room, tag, status, body, message } => {
            // OnlineDialog.handleYikeUniteSgf knows `ping`, `error` and `resp` (OD 4153-4166).
            if !matches!(tag.as_str(), "ping" | "error" | "resp")
                || message.len() > MAX_TEXT
                || body.len() > 4 * MAX_BODY_CHARS
                || body.chars().count() > MAX_BODY_CHARS
            {
                return;
            }
            page_report(&app, PageReport::Unite { room, tag, status, body, message }, sent);
        }
        Report::Board { url, board } => {
            if let Some(url) = reported_url(&url) {
                // A board that does not read as one is no board to click.
                page_report(&app, PageReport::Board { url, board: serde_json::from_value(board).ok() }, sent);
            }
        }
    }
}

/// An address the page reports, in the form the navigations have it.
fn reported_url(text: &str) -> Option<String> {
    (text.len() <= MAX_TEXT).then(|| page_url(text)).flatten().map(String::from)
}

/// The time by the clock of the page's reports (JavaScript `Date.now()`, whole milliseconds and
/// less than one more for reports of the same one), after every report already sent.
fn page_time() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |t| t.as_millis() as f64 + 1.0)
}

/// A report of the page, or an address the app itself knows, as of `sent` ([`page_time`]). BF
/// `onAddressChange` (311-337): the toolbar's address field and the follow flow hear each new page
/// address.
fn page_report(app: &AppHandle, report: PageReport, sent: f64) {
    let shared = app.state::<State>().inner().clone();
    let (moved, changed) = {
        let mut wb = shared.workbench.lock().unwrap();
        if wb.online_page_overtaken(&report, sent) {
            return;
        }
        let moved = {
            // Held for this only: the main thread waits for it (`forget_address`).
            let state = app.state::<PageState>();
            let mut last = state.address.lock().unwrap();
            let moved = match &report {
                PageReport::Address { url } if *last == *url => return,
                PageReport::Address { url } | PageReport::Board { url, .. } if *last != *url => Some(url.clone()),
                _ => None,
            };
            if let Some(url) = &moved {
                last.clone_from(url);
            }
            moved
        };
        (moved, wb.online_page(report))
    };
    if let Some(url) = moved {
        let _ = app.emit_to(EventTarget::webview(BAR), ADDRESS_EVENT, serde_json::json!({ "url": url }));
    }
    if changed {
        publish(app, &shared);
    }
}

/// The next page load reports its address even when it equals the last one (the toolbar's
/// field may have been edited).
fn forget_address(app: &AppHandle) {
    app.state::<PageState>().address.lock().unwrap().clear();
}

/// The follow flow's page work.
pub fn page_job(app: &AppHandle, shared: &Shared, job: OnlineJob) {
    let state = app.state::<PageState>();
    let page = app.get_webview(PAGE);
    match job {
        // BF installYikeUnitePoller (1087-1100): remembered for later page loads.
        OnlineJob::UnitePoller { room, interval_ms, .. } => {
            *state.poller.lock().unwrap() = Some((room, interval_ms));
            match page {
                Some(page) => {
                    let _ = page.eval(start_poller(room, interval_ms));
                }
                None => {
                    let unavailable = PageReport::Unite {
                        room,
                        tag: "unavailable".into(),
                        status: 0,
                        body: String::new(),
                        message: String::new(),
                    };
                    if shared.workbench.lock().unwrap().online_page(unavailable) {
                        publish(app, shared);
                    }
                }
            }
        }
        // BF stopYikeUnitePoller (1201-1212).
        OnlineJob::StopUnitePoller => {
            *state.poller.lock().unwrap() = None;
            if let Some(page) = page {
                let _ = page.eval(STOP_POLLER);
            }
        }
        OnlineJob::ReadUnite => {
            if let Some(page) = page {
                let _ = page.eval(READ_ROOM);
            }
        }
        // BF 327-331: `browser_.loadURL(url)` after an automatic room switch. A 弈客 room switch
        // only changes the address's fragment, which a navigation would take as a same-document
        // jump; the page reloads at that address so its hooks see the room's first request.
        OnlineJob::ReloadPage { url } => {
            if let (Some(page), Some(url)) = (page, page_url(&url)) {
                let target = serde_json::to_string(url.as_str()).expect("a string serializes");
                let _ = page.eval(format!("if(location.href!=={target}){{location.replace({target});}}location.reload();"));
            }
        }
        OnlineJob::Get { .. } | OnlineJob::Send { .. } | OnlineJob::Connect { .. } | OnlineJob::Close { .. } => {}
    }
}

fn start_poller(room: u64, interval_ms: u64) -> String {
    // `Math.max(500, intervalMs)` (BF 1100).
    let period = interval_ms.max(500);
    format!("window.__lizzieYikeUnite&&window.__lizzieYikeUnite.start('{room}',{period});")
}

const STOP_POLLER: &str = "window.__lizzieYikeUnite&&window.__lizzieYikeUnite.stop();";
const READ_ROOM: &str = "window.__lizzieYikeUnite&&window.__lizzieYikeUnite.read();";

/// Main-frame document-start script of every 弈客 page document.
///
/// (1) Address reporter: load, `hashchange`, `popstate`, `history.pushState/replaceState`.
/// (2) The 对局室 poller of BF `installYikeUnitePoller` (1087-1199): hooks fetch,
/// XMLHttpRequest and WebSocket, captures the page's own
/// `game-server.yikeweiqi.com/game/info?id=<room>` request (with its login state) and replays
/// it every `max(500, interval)` ms, plus 80 ms after any 弈客 WebSocket message. Java injected
/// the hooks when following started and on each load; here they are in place from document
/// start and stay silent until `start` names the room, so the page's first request is never
/// missed. The page's latest request for another room is kept (also across `stop`): `start`
/// adopts it when it is for the new room and replays it at once. Requests overlap; an answer to an
/// earlier one than the last delivered is dropped, or it would take the room's newer moves back.
/// (3) The board reporter: where the site's own WGo board can be clicked, in physical pixels
/// (Java `BrowserFrame` sent CSS pixels, which miss on a scaled screen). `WGo.Board.prototype` is
/// hooked before the site makes a board, which shows the instance; its numbers are measured every
/// 250 ms and reported when they change, so that sizes, screens, routes and covering dialogs need
/// no listeners of their own; also every 2 s, in case a report was lost. Exactly one whole board
/// that nothing covers at its centre and corners is a board; anything else is `null`, never a guess
/// from the picture.
///
/// Every report carries when it was sent, strictly later than the one before it, for
/// `Workbench::online_page_overtaken`.
const PAGE_SCRIPT: &str = r#"(function(){
if(location.protocol!=='https:'||!/(^|\.)yikeweiqi\.com$/i.test(location.hostname))return;
if(window.__lizzieYikeUnite)return;
var sent=0;
var invoke=function(report){sent=Math.max(sent+0.01,Date.now());
try{var p=window.__TAURI_INTERNALS__.invoke('plugin:yike-page|report',{report:report,sent:sent});if(p&&p.catch)p.catch(function(){});}catch(e){}};
var lastHref='';
var lastBoard='',boardAt=0;
var reportAddress=function(){var h=location.href;if(h===lastHref)return;lastHref=h;lastBoard='';invoke({kind:'address',url:h});};
window.addEventListener('hashchange',reportAddress,{passive:true});
window.addEventListener('popstate',reportAddress,{passive:true});
try{var origPush=history.pushState;history.pushState=function(){var r=origPush.apply(this,arguments);setTimeout(reportAddress,0);return r;};}catch(e){}
try{var origReplace=history.replaceState;history.replaceState=function(){var r=origReplace.apply(this,arguments);setTimeout(reportAddress,0);return r;};}catch(e){}
if(document.readyState==='loading'){document.addEventListener('DOMContentLoaded',reportAddress);}else{reportAddress();}
var boards=new Map(),hooked=null;
var hookBoards=function(){var B=window.WGo&&window.WGo.Board;if(!B||!B.prototype||B===hooked)return;hooked=B;
Object.getOwnPropertyNames(B.prototype).forEach(function(n){var f=B.prototype[n];if(n==='constructor'||typeof f!=='function')return;
B.prototype[n]=function(){if(!boards.has(this))boards.set(this,false);return f.apply(this,arguments);};});};
try{var wgo=window.WGo;Object.defineProperty(window,'WGo',{configurable:true,enumerable:true,get:function(){return wgo;},
set:function(v){wgo=v;Promise.resolve().then(hookBoards);}});}catch(e){}
var measureBoard=function(){
hookBoards();
var shown=[];boards.forEach(function(seen,b){
if(b.element&&b.element.isConnected){boards.set(b,true);shown.push(b);}else if(seen){boards.delete(b);}});
if(shown.length!==1)return null;
var b=shown[0],s=b.section||{},canvas=b.element.querySelector('canvas');
if(!canvas||s.top||s.right||s.bottom||s.left)return null;
var c=canvas.getBoundingClientRect(),r=b.pixelRatio||1,d=window.devicePixelRatio,n=b.size;
if(Math.abs(canvas.width/r-c.width)>1||Math.abs(canvas.height/r-c.height)>1)return null;
var x=c.left+b.left/r,y=c.top+b.top/r,w=b.fieldWidth/r,h=b.fieldHeight/r;
var free=[[0,0],[n-1,0],[(n-1)/2,(n-1)/2],[0,n-1],[n-1,n-1]].every(function(p){
var px=x+w*p[0],py=y+h*p[1];return isFinite(px)&&isFinite(py)&&b.element.contains(document.elementFromPoint(px,py));});
return free?{left:c.left*d,top:c.top*d,width:c.width*d,height:c.height*d,size:n,firstX:x*d,firstY:y*d,cellX:w*d,cellY:h*d}:null;
};
var reportBoard=function(){var board=null;try{board=measureBoard();}catch(e){}
var now=JSON.stringify([location.href,board]),at=Date.now();if(now===lastBoard&&Math.abs(at-boardAt)<2000)return;lastBoard=now;boardAt=at;invoke({kind:'board',url:location.href,board:board});};
reportBoard();setInterval(reportBoard,250);
var ROOM='',PERIOD=1000,poller=null,debounce=null,saved=null,early=null;
var send=function(tag,body,room){var r=room===undefined?ROOM:room;if(ROOM===''||r!==ROOM)return;
if(tag==='resp'){invoke({kind:'unite',room:Number(r),tag:'resp',status:body.status,body:body.body,message:''});}
else{invoke({kind:'unite',room:Number(r),tag:tag,status:0,body:'',message:String(body).substring(0,2000)});}};
var matchHttp=function(u){return typeof u==='string'&&u.indexOf('game-server.yikeweiqi.com/game/info')>=0;};
var matchRoom=function(u){return ROOM!==''&&matchHttp(u)&&new RegExp('[?&]id='+ROOM+'(&|#|$)').test(u);};
var asked=0,answered=0;
var deliverResp=function(room,status,text,turn){if(turn<answered)return;answered=turn;send('resp',{status:status,body:text.substring(0,500000)},room);};
var origFetch=window.fetch;
var XO=window.XMLHttpRequest;
var origXOpen=XO&&XO.prototype.open,origXSend=XO&&XO.prototype.send,origXSetHdr=XO&&XO.prototype.setRequestHeader;
var poll=function(){
if(!saved)return;
if(!matchRoom(saved.url)){saved=null;send('ping','cleared stale request');return;}
var s=saved,room=ROOM,turn=++asked;
if(s.kind==='fetch'){try{
origFetch(s.req.clone()).then(function(r){return r.clone().text().then(function(t){deliverResp(room,r.status,t,turn);});}).catch(function(e){send('error','poll fetch: '+e,room);});
}catch(e){send('error','poll fetch throw: '+e);}}
else if(s.kind==='xhr'){try{
var x=new XO();
origXOpen.call(x,s.method||'GET',s.url,true);
if(s.headers){for(var k in s.headers){try{origXSetHdr.call(x,k,s.headers[k]);}catch(e){}}}
x.addEventListener('load',function(){deliverResp(room,x.status,x.responseText||'',turn);});
x.addEventListener('error',function(){send('error','poll xhr: network',room);});
origXSend.call(x,s.body||null);
}catch(e){send('error','poll xhr throw: '+e);}}
};
var startPolling=function(){
if(poller)return;
send('ping','start polling kind='+(saved?saved.kind:'waiting')+' period='+PERIOD);
poller=setInterval(poll,PERIOD);
};
var captured=function(entry,status,text,turn){
if(matchRoom(entry.url)){deliverResp(ROOM,status,text,turn);if(!saved){saved=entry;startPolling();}}
else if(matchHttp(entry.url)){early=entry;}
};
if(origFetch){window.fetch=function(input,init){
var url=typeof input==='string'?input:(input&&input.url?input.url:String(input||''));
var entry=null,turn=0;
if(matchHttp(url)){turn=++asked;try{var req=null;
if(input&&typeof input!=='string'&&typeof input.clone==='function'){req=input.clone();}
else if(typeof Request!=='undefined'){req=new Request(url,init||{});}
if(req)entry={kind:'fetch',url:url,req:req};
}catch(e){send('error','save fetch: '+e);}}
var p=origFetch.apply(this,arguments);
if(entry){p.then(function(r){r.clone().text().then(function(t){captured(entry,r.status,t,turn);}).catch(function(){});}).catch(function(){});}
return p;};}
if(XO&&XO.prototype){var XP=XO.prototype;
XP.open=function(m,u){this.__yikeUrl=String(u);this.__yikeMethod=m;this.__yikeHdrs={};return origXOpen.apply(this,arguments);};
XP.setRequestHeader=function(k,v){try{this.__yikeHdrs=this.__yikeHdrs||{};this.__yikeHdrs[k]=v;}catch(e){}return origXSetHdr.apply(this,arguments);};
XP.send=function(body){var x=this;x.__yikeBody=body;
if(matchHttp(x.__yikeUrl)){var turn=++asked;x.addEventListener('load',function(){try{
captured({kind:'xhr',url:x.__yikeUrl,method:x.__yikeMethod||'GET',headers:x.__yikeHdrs||{},body:x.__yikeBody},x.status,x.responseText||'',turn);
}catch(e){}});}
return origXSend.apply(this,arguments);};}
var WSO=window.WebSocket;
if(WSO){var WSP=function(url,protocols){
var ws=protocols?new WSO(url,protocols):new WSO(url);
if(String(url).indexOf('yikeweiqi.com')>=0){
send('ping','ws-open');
ws.addEventListener('message',function(){
if(saved){if(debounce)clearTimeout(debounce);debounce=setTimeout(function(){debounce=null;poll();},80);}
});}
return ws;};
WSP.prototype=WSO.prototype;WSP.CONNECTING=WSO.CONNECTING;WSP.OPEN=WSO.OPEN;WSP.CLOSING=WSO.CLOSING;WSP.CLOSED=WSO.CLOSED;
window.WebSocket=WSP;}
window.__lizzieYikeUnite={
start:function(room,period){
if(poller){clearInterval(poller);poller=null;}
ROOM=String(room);PERIOD=period;
if(saved&&!matchRoom(saved.url)){send('ping','cleared stale request');saved=null;}
send('ping','hook installed for room='+ROOM);
if(!saved&&early&&matchRoom(early.url)){saved=early;}
early=null;
startPolling();poll();
},
stop:function(){
if(poller){clearInterval(poller);poller=null;}
if(debounce){clearTimeout(debounce);debounce=null;}
saved=null;ROOM='';
},
read:poll};
})();"#;

/// Java `LizzieFrame.bowser` / `BrowserFrame.openURL` (BF 653-672): reuses or creates the 弈客
/// web window, loads `url`, sets the base title, re-applies the saved placement
/// (`setFrameSize`) and shows it.
#[tauri::command]
pub async fn open_yike_browser(app: AppHandle, url: String, title: String) -> Result<(), ApiError> {
    let url = page_url(&url).ok_or_else(not_yike)?;
    // The window draws its own title bar: bounds left past a screen's edge, or on a screen taken
    // away, come back onto one (`WindowPlacement::fit`) where it can be seen and moved, and Java's
    // default bounds are cut to a screen too small for them.
    let monitors = app.available_monitors().unwrap_or_default();
    let areas = super::work_areas(&monitors);
    let saved = app.state::<State>().workbench.lock().unwrap().persisted().yike_browser;
    // The bounds to open at, and the screen whose work area they went onto.
    let opening = saved.map(|p| p.fit_onto(&areas)).or_else(|| fitted_default(&app, &monitors, &areas));
    let bounds = opening.map(|(p, _)| p);
    let screen = opening.and_then(|(_, index)| index).and_then(|index| monitors.get(index));
    forget_address(&app);
    if let Some(window) = app.get_window(BROWSER) {
        if let Some(page) = app.get_webview(PAGE) {
            let at = page_time();
            page.navigate(url.clone()).map_err(failed)?;
            // Known before the page says so: the window shows again at once, and the board of the
            // room it leaves must not be clicked meanwhile.
            page_report(&app, PageReport::Address { url: url.to_string() }, at);
        }
        let _ = window.set_title(&title);
        place(&window, bounds);
        let _ = window.unminimize();
        let _ = window.show();
        shown_changed(&window);
        let _ = window.set_focus();
        return Ok(());
    }
    // The saved size goes in at creation: set on the built frameless window, Windows measures the
    // frame with the creation-time inset and the content grows by the difference.
    let (width, height) = opening_size(&app, bounds, screen);
    let builder = super::window_frame::browser(&app).map_err(failed)?
        .grounded(&app)
        .title(title)
        .inner_size(width, height)
        .position(DEFAULT_POSITION.0, DEFAULT_POSITION.1)
        .visible(false);
    let window = builder.build().map_err(failed)?;
    if let Some(p) = bounds {
        let _ = window.set_position(PhysicalPosition::new(p.x, p.y));
        // Its normal bounds until it is moved or resized, also when it opens maximized.
        app.state::<State>().workbench.lock().unwrap().track_yike_browser(p);
    }
    let scale = window.scale_factor().map_err(failed)?;
    let size = window.inner_size().map_err(failed)?.to_logical::<f64>(scale);
    let bar = WebviewBuilder::new(BAR, WebviewUrl::App(format!("yikebrowser.html?url={}", encode_component(url.as_str())).into()))
        .grounded(&app)
        .webview_data(&app)
        .disable_drag_drop_handler();
    window
        .add_child(bar, LogicalPosition::new(0.0, 0.0), LogicalSize::new(size.width, BAR_HEIGHT))
        .map_err(failed)?;
    window
        .add_child(
            page_builder(&app, url),
            LogicalPosition::new(0.0, BAR_HEIGHT),
            LogicalSize::new(size.width, (size.height - BAR_HEIGHT).max(0.0)),
        )
        .map_err(failed)?;
    #[cfg(target_os = "linux")]
    {
        pack_bar(&app);
        page_resize_edges(&app);
    }
    // Windows: tauri-runtime-wry gives a frameless window its resize edges only with a main
    // webview, or when its resizability is set; set over the two webviews, the edges lie above
    // them.
    #[cfg(target_os = "windows")]
    let _ = window.set_resizable(true);
    let laid_out = window.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }) {
            layout(&laid_out);
        }
        if matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
            normal_bounds::tracked(&laid_out, keep_bounds);
            shown_changed(&laid_out);
        }
    });
    // Closed maximized, it opens maximized over its normal bounds, maximized before it shows so
    // that it does not show normal first.
    if bounds.is_some_and(|p| p.maximized) {
        let _ = window.maximize();
    }
    window.show().map_err(failed)?;
    shown_changed(&window);
    let _ = window.set_focus();
    // Java's first focusable component, the address field (the back button is not focusable),
    // takes the keys of a new window. Focusing a window of two child webviews does not focus
    // either (macOS leaves the keys with the window), so the toolbar takes them explicitly.
    if let Some(bar) = app.get_webview(BAR) {
        let _ = bar.set_focus();
    }
    Ok(())
}

/// Java `bowserX/Y/Width/Height` defaults (LizzieFrame.java:496-499).
const DEFAULT_POSITION: (f64, f64) = (-5.0, 0.0);
const DEFAULT_SIZE: (f64, f64) = (1240.0, 750.0);

/// Java's default bounds fitted onto the work area (`WindowPlacement::fit_onto`), in physical
/// pixels at the primary display's scale, with the index of that work area: moved off a panel
/// along the screen's edge and cut to a screen too small for them. Java's default reaches 5 px
/// past the screen's left edge, into the frame's border; it keeps that overhang where the work
/// area it went onto starts at its screen's left edge, and lies against the work area where a
/// panel takes that edge. `None` where Java's default fits as it is, or no screen is known.
fn fitted_default(
    app: &AppHandle,
    monitors: &[tauri::Monitor],
    areas: &[[i32; 4]],
) -> Option<(WindowPlacement, Option<usize>)> {
    let scale = app.primary_monitor().ok().flatten().map_or(1.0, |m| m.scale_factor());
    let px = |v: f64| (v * scale).round();
    let default = WindowPlacement {
        x: px(DEFAULT_POSITION.0) as i32,
        y: px(DEFAULT_POSITION.1) as i32,
        width: px(DEFAULT_SIZE.0) as u32,
        height: px(DEFAULT_SIZE.1) as u32,
        maximized: false,
    };
    if areas.is_empty() {
        return None;
    }
    let (fitted, target) = WindowPlacement { x: 0, ..default }.fit_onto(areas);
    let screen_edge = target
        .is_some_and(|i| areas[i][0] == fitted.x && monitors.get(i).is_some_and(|m| m.position().x == fitted.x));
    let fitted = if screen_edge { WindowPlacement { x: fitted.x + default.x, ..fitted } } else { fitted };
    (fitted != default).then_some((fitted, target))
}

/// BF `setFrameSize` (645-651): the placement saved when the window last closed (or Java's
/// default fitted onto the work area), else Java's default. A window closed maximized is still
/// maximized over the normal bounds the desktop keeps for it; otherwise saved maximized bounds are
/// set as its normal ones first, which 还原 returns to.
fn place(window: &Window, saved: Option<WindowPlacement>) {
    let maximized = window.is_maximized().unwrap_or(false);
    let reopen_maximized = saved.is_some_and(|p| p.maximized);
    if maximized && reopen_maximized {
        return;
    }
    if maximized {
        let _ = window.unmaximize();
    }
    match saved {
        Some(p) => {
            let _ = window.set_size(PhysicalSize::new(p.width, p.height));
            let _ = window.set_position(PhysicalPosition::new(p.x, p.y));
        }
        None => {
            let _ = window.set_size(LogicalSize::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1));
            let _ = window.set_position(LogicalPosition::new(DEFAULT_POSITION.0, DEFAULT_POSITION.1));
        }
    }
    if reopen_maximized {
        let _ = window.maximize();
    }
}

/// The content size a new window opens at, in logical pixels: that of its opening bounds at the
/// scale of `screen`, the one whose work area they went onto (the primary display without one), or
/// Java's default.
fn opening_size(app: &AppHandle, bounds: Option<WindowPlacement>, screen: Option<&tauri::Monitor>) -> (f64, f64) {
    let Some(p) = bounds else { return DEFAULT_SIZE };
    let scale = screen
        .map(|m| m.scale_factor())
        .or_else(|| app.primary_monitor().ok().flatten().map(|m| m.scale_factor()))
        .unwrap_or(1.0);
    (f64::from(p.width) / scale, f64::from(p.height) / scale)
}

/// Linux: tauri-runtime-wry puts child webviews into the window's `GtkBox`, each expanding, and
/// their bounds apply only inside a `GtkFixed` (wry `add_to_container` / `set_bounds`); the bar
/// keeps its height and the page takes the rest, which `layout` cannot do there.
#[cfg(target_os = "linux")]
fn pack_bar(app: &AppHandle) {
    let Some(bar) = app.get_webview(BAR) else { return };
    let _ = bar.with_webview(|platform| {
        use gtk::prelude::*;
        let view = platform.inner();
        view.set_size_request(-1, BAR_HEIGHT as i32);
        if let Some(parent) = view.parent().and_then(|p| p.downcast::<gtk::Box>().ok()) {
            parent.set_child_packing(&view, false, false, 0, gtk::PackType::Start);
        }
    });
}

/// Linux: the frameless window resizes from the page's left, right and bottom edges as from the
/// window bar's (chrome/windowBar.ts, which the toolbar's page draws): within 5 px of an edge,
/// from a corner within 16 px of it, the pointer showing the direction; not while maximized or
/// fullscreen, when the page gets those presses.
/// tauri-runtime-wry gives these edges only to a window's main webview.
#[cfg(target_os = "linux")]
fn page_resize_edges(app: &AppHandle) {
    use gtk::gdk::{Cursor, EventMask, WindowEdge, WindowState};
    use gtk::glib::Propagation;
    use gtk::prelude::*;

    const EDGE: f64 = 5.0;
    const CORNER: f64 = 16.0;
    // The edge under the page's point (x, y), when the window resizes from its edges now.
    fn edge(view: &gtk::Widget, (x, y): (f64, f64)) -> Option<(gtk::Window, WindowEdge)> {
        let window = view.toplevel()?.downcast::<gtk::Window>().ok()?;
        let fullscreen = window.window().is_some_and(|w| w.state().contains(WindowState::FULLSCREEN));
        if window.is_decorated() || !window.is_resizable() || window.is_maximized() || fullscreen {
            return None;
        }
        let (width, height) = (f64::from(view.allocated_width()), f64::from(view.allocated_height()));
        let side = |at: f64, reach: f64| if at < reach { -1 } else if at >= width - reach { 1 } else { 0 };
        let on_column = side(x, EDGE) != 0;
        let bottom = y >= height - if on_column { CORNER } else { EDGE };
        let horizontal = side(x, if y >= height - EDGE { CORNER } else { EDGE });
        let edge = match (bottom, horizontal) {
            (false, -1) => WindowEdge::West,
            (false, 1) => WindowEdge::East,
            (true, -1) => WindowEdge::SouthWest,
            (true, 0) => WindowEdge::South,
            (true, 1) => WindowEdge::SouthEast,
            _ => return None,
        };
        Some((window, edge))
    }

    let Some(page) = app.get_webview(PAGE) else { return };
    let _ = page.with_webview(|platform| {
        let view = platform.inner();
        view.add_events(EventMask::POINTER_MOTION_MASK | EventMask::BUTTON_PRESS_MASK);
        // The motion and the press in the band belong to the window's edge, not to the page.
        view.connect_motion_notify_event(|view, event| {
            let Some((_, edge)) = edge(view.upcast_ref(), event.position()) else { return Propagation::Proceed };
            let name = match edge {
                WindowEdge::West | WindowEdge::East => "ew-resize",
                WindowEdge::South => "ns-resize",
                WindowEdge::SouthWest => "nesw-resize",
                _ => "nwse-resize",
            };
            if let Some(window) = view.window() {
                window.set_cursor(Cursor::from_name(&window.display(), name).as_ref());
            }
            Propagation::Stop
        });
        view.connect_button_press_event(|view, event| {
            let found = if event.button() == 1 { edge(view.upcast_ref(), event.position()) } else { None };
            let Some((window, edge)) = found else { return Propagation::Proceed };
            let (x, y) = event.root();
            window.begin_resize_drag(edge, 1, x as i32, y as i32, event.time());
            Propagation::Stop
        });
    });
}

/// The toolbar strip across the top, the page below it (BF 450-453, `BorderLayout`).
fn layout(window: &Window) {
    let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor()) else {
        return;
    };
    let size = size.to_logical::<f64>(scale);
    for webview in window.webviews() {
        let (y, height) = if webview.label() == BAR {
            (0.0, BAR_HEIGHT)
        } else {
            (BAR_HEIGHT, (size.height - BAR_HEIGHT).max(0.0))
        };
        let _ = webview.set_position(LogicalPosition::new(0.0, y));
        let _ = webview.set_size(LogicalSize::new(size.width, height));
    }
}

fn page_builder(app: &AppHandle, url: Url) -> WebviewBuilder<Wry> {
    let popups = app.clone();
    WebviewBuilder::new(PAGE, WebviewUrl::External(url))
        .initialization_script(PAGE_SCRIPT)
        .disable_drag_drop_handler()
        .webview_data(app)
        .on_navigation(allowed_navigation)
        .on_new_window(move |url, _| {
            popup(&popups, url);
            NewWindowResponse::Deny
        })
        .on_page_load(|webview, payload| page_loaded(&webview, payload.url(), payload.event()))
}

/// Only 弈客 documents load in the page, plus the inert `about:` / 弈客 `blob:` frames its
/// documents create and the frames of the 腾讯验证码 the 弈客 login shows (`TJCaptcha.js` from
/// `turing.captcha.qcloud.com`). WebKitGTK and WKWebView ask this for frames as well as the
/// page, so a refused captcha frame would leave the login's 人机验证 blank. None of these
/// documents reaches the bridge: its capability and [`report`] admit 弈客 addresses only.
fn allowed_navigation(url: &Url) -> bool {
    match url.scheme() {
        "https" => is_yike_address(url) || is_captcha(url),
        "about" => true,
        "blob" => Url::parse(url.path()).is_ok_and(|inner| is_yike_address(&inner)),
        _ => false,
    }
}

/// The 腾讯验证码 (Tencent Captcha) hosts, default port.
fn is_captcha(url: &Url) -> bool {
    const HOSTS: [&str; 3] = ["captcha.qcloud.com", "captcha.gtimg.com", "captcha.qq.com"];
    url.port().is_none()
        && url
            .host_str()
            .is_some_and(|h| HOSTS.iter().any(|d| h == *d || h.strip_suffix(d).is_some_and(|p| p.ends_with('.'))))
}

/// BF `onBeforePopup` (372-388): a 弈客 popup loads in the page itself; any other address goes
/// to the system browser.
fn popup(app: &AppHandle, url: Url) {
    if is_yike_address(&url) {
        if let Some(page) = app.get_webview(PAGE) {
            let _ = page.navigate(url);
        }
    } else if matches!(url.scheme(), "http" | "https") {
        let _ = app.opener().open_url(url.as_str(), None::<&str>);
    }
}

/// Each load reports its address; while following a 对局室 the poller is started in the new
/// document (BF onLoadStart / onLoadEnd 198-209).
fn page_loaded(webview: &Webview, url: &Url, event: PageLoadEvent) {
    if is_yike_address(url) {
        let app = webview.app_handle().clone();
        let (url, at) = (url.to_string(), page_time());
        // Load events arrive on the main thread; the workbench is not locked there.
        tauri::async_runtime::spawn_blocking(move || page_report(&app, PageReport::Address { url }, at));
    }
    if matches!(event, PageLoadEvent::Finished) {
        let poller = *webview.state::<PageState>().poller.lock().unwrap();
        if let Some((room, interval_ms)) = poller {
            let _ = webview.eval(start_poller(room, interval_ms));
        }
    }
}

/// 后退 (BF 404-410: `if (browser_.canGoBack()) browser_.goBack()`).
#[tauri::command]
pub fn yike_browser_back(app: AppHandle) {
    if let Some(page) = app.get_webview(PAGE) {
        let _ = page.eval("history.back();");
    }
}

/// 加载 / Enter in the address field (BF 291-308, 413-422): loads `url` in the page.
#[tauri::command]
pub fn yike_browser_navigate(app: AppHandle, url: String) -> Result<(), ApiError> {
    let url = page_url(&url).ok_or_else(not_yike)?;
    let page = app.get_webview(PAGE).ok_or_else(|| ApiError::new(ErrorKind::Unavailable, "the Yike page is not open"))?;
    forget_address(&app);
    page.navigate(url).map_err(failed)
}

/// The web window hides on close (BF windowClosing 464-476).
pub fn hides_on_close(label: &str) -> bool {
    label == BROWSER
}

/// The web window's placement is kept for its next opening (BF 468-473: `bowserX/Y/Width/
/// Height`): its latest normal bounds and whether it is maximized; then the window hides.
pub fn hide(window: &Window) {
    if let Some(normal) = normal_bounds::settled(window) {
        keep_bounds(window, normal);
    }
    let maximized = window.is_maximized().unwrap_or(false);
    {
        let shared = window.app_handle().state::<State>();
        let mut wb = shared.workbench.lock().unwrap();
        wb.record_yike_browser(maximized);
        wb.yike_browser_shown(false);
    }
    let _ = window.hide();
}

/// Whether the web window can take clicks now: Windows takes a minimized window's page out of it,
/// where a click posted to it is lost without an error. Minimizing and restoring move or resize it.
fn shown_changed(window: &Window) {
    let shown = window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false);
    window.app_handle().state::<State>().workbench.lock().unwrap().yike_browser_shown(shown);
}

/// The web window's latest normal bounds, kept until it closes.
fn keep_bounds(window: &Window, normal: WindowPlacement) {
    window.app_handle().state::<State>().workbench.lock().unwrap().track_yike_browser(normal);
}

/// Application exit: the hidden window must not keep it running.
pub fn destroy(app: &AppHandle) {
    if let Some(window) = app.get_window(BROWSER) {
        let _ = window.destroy();
    }
}

/// `encodeURIComponent`.
fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn not_yike() -> ApiError {
    ApiError::new(ErrorKind::InvalidArgument, "only Yike addresses open in the Yike web window")
}

fn failed(error: tauri::Error) -> ApiError {
    ApiError::new(ErrorKind::Unavailable, format!("the Yike web window failed: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(url: &str) -> bool {
        allowed_navigation(&Url::parse(url).unwrap())
    }

    #[test]
    fn the_page_loads_yike_and_the_login_captcha_only() {
        assert!(allowed("https://home.yikeweiqi.com/#/unite/1"));
        assert!(allowed("https://turing.captcha.qcloud.com/cap_union_new_show?aid=1"));
        assert!(allowed("https://captcha.gtimg.com/x.html"));
        assert!(!allowed("https://evilcaptcha.qcloud.com.example/"));
        assert!(!allowed("https://notcaptcha.qcloud.com/"));
        assert!(!allowed("http://turing.captcha.qcloud.com/"));
        assert!(!allowed("https://turing.captcha.qcloud.com:8443/"));
        assert!(!allowed("https://example.com/"));
    }
}
