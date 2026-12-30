package app.real.studio;

import android.app.PendingIntent;

import android.app.Activity;
import android.content.*;
import android.database.Cursor;
import android.graphics.Insets;
import android.net.Uri;
import android.opengl.GLSurfaceView;
import android.os.*;
import android.provider.OpenableColumns;
import android.text.InputType;
import android.view.*;
import android.view.inputmethod.*;
import android.widget.Toast;
import java.io.*;
import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

public final class MainActivity extends Activity {
    private static final int OPEN = 1, IMPORT = 2, IMAGE = 3, GIVE = 4, SONG = 5, REFERENCE = 77;
    private Screen screen;
    private File projects, scratch;
    /** Finished file waiting for a place to go. */
    private String giving;

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        if (b != null) giving = b.getString("giving");
        projects = new File(getFilesDir(), "projects");
        scratch = new File(getCacheDir(), "scratch");
        Core.app=getApplicationContext();
        Core.init(getApplicationContext(), new File(getFilesDir(), "settings").getPath(), projects.getPath(), scratch.getPath());
        if (Build.VERSION.SDK_INT >= 30) getWindow().setDecorFitsSystemWindows(false);
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams lp = getWindow().getAttributes();
            lp.layoutInDisplayCutoutMode = Build.VERSION.SDK_INT >= 30 ? WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS : WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            getWindow().setAttributes(lp);
        }
        if (Build.VERSION.SDK_INT >= 30) new Thread(this::noteExit, "exit-report").start();
        screen = new Screen();
        setContentView(screen);
        screen.requestFocus();
        screen.post(this::immerse);
    }
    // Save only OS diagnostics, locally, for the user's Copy problem report button.
    @android.annotation.TargetApi(30)
    // Read only bounded, non-content diagnostics from the Android tombstone.
    // Never copy raw logs, memory dumps, file paths or abort strings to the report.
    private static final class Proto {
        final byte[] data;
        int p, end, field, start, stop;
        long value;
        Proto(byte[] b,int a,int z) { data=b; p=a; end=z; }
        long number() throws IOException {
            long v=0;
            for(int i=0;i<64 && p<end;i+=7) {
                int x=data[p++]&255;
                v|=(long)(x&127)<<i;
                if(x<128) return v;
            }
            throw new IOException();
        }
        boolean next() throws IOException {
            if(p>=end) return false;
            int tag=(int)number(); field=tag>>>3;
            int type=tag&7;
            value=0;
            if(type==0) value=number();
            long len=type==2?number():type==1?8:type==5?4:type==0?0:-1;
            if(len<0 || len>end-p) throw new IOException();
            start=p; p+=(int)len; stop=p;
            return true;
        }
        Proto sub(){return new Proto(data,start,stop);}
        String str(){return new String(data,start,Math.min(512,stop-start),java.nio.charset.StandardCharsets.UTF_8);}
    }
    private static String nativeInfo(android.app.ApplicationExitInfo e) {
        StringBuilder result=new StringBuilder();
        try(InputStream in=e.getTraceInputStream()){
            if(in==null) return "";
            byte[] data=new byte[2*1024*1024];
            int n=0,k;
            while(n<data.length && (k=in.read(data,n,data.length-n))>0) n+=k;
            Proto t=new Proto(data,0,n);
            long tid=-1;
            while(t.next()){
                if(t.field==6) tid=t.value;
                if(t.field==14){
                    String msg=t.str().toLowerCase(java.util.Locale.ROOT);
                    for(String s:new String[]{"stack overflow","stack corruption","out of memory","allocation","scudo","fortify","jni","panic","assertion","mutex","fdsan","terminate"}) {
                        if(msg.contains(s)){result.append("Abort category: ").append(s).append("\n");break;}
                    }
                }
                if(t.field!=16) continue;
                Proto entry=t.sub(), thread=null;
                long id=-2;
                while(entry.next()){if(entry.field==1) id=entry.value; if(entry.field==2) thread=entry.sub();}
                if(id!=tid || thread==null) continue;
                int frames=0;
                while(thread.next()){
                    if(thread.field==2){
                        String name=thread.str();
                        result.append("Native thread: ").append(name.matches("GLThread.*|model-worker|python|main|RenderThread")?name:"other").append("\n");
                    }
                    if(thread.field!=4 || frames++>=16) continue;
                    Proto f=thread.sub(); long pc=0; String so="unknown";
                    while(f.next()){
                        if(f.field==1) pc=f.value;
                        if(f.field==6){
                            String base=new File(f.str()).getName();
                            if(base.matches("[a-zA-Z0-9_.+-]+[.]so")) so=base;
                        }
                    }
                    result.append(so).append("+").append(Long.toHexString(pc)).append(" ");
                }
                break;
            }
        }catch(Exception unavailable){ /* traces expire independently of exit records */ }
        return result.length()==0?"":result.toString()+"\n";
    }
    private void noteExit() {
        try {
            java.util.List<android.app.ApplicationExitInfo> history =
                getSystemService(android.app.ActivityManager.class).getHistoricalProcessExitReasons(getPackageName(), 0, 3);
            File dir = new File(getFilesDir(), "settings");
            dir.mkdirs();
            try (java.io.FileWriter out = new java.io.FileWriter(new File(dir, "last-exit.txt"))) {
                for (android.app.ApplicationExitInfo e : history) {
                    String why;
                    switch (e.getReason()) {
                        case android.app.ApplicationExitInfo.REASON_LOW_MEMORY: why = "low memory"; break;
                        case android.app.ApplicationExitInfo.REASON_ANR: why = "not responding"; break;
                        case android.app.ApplicationExitInfo.REASON_CRASH_NATIVE: why = "native crash"; break;
                        case android.app.ApplicationExitInfo.REASON_CRASH: why = "Java crash"; break;
                        default: why = "reason " + e.getReason();
                    }
                    // Exit summary
                    out.write("[" + e.getTimestamp()/1000 + "] Android " + (e.getProcessName().endsWith(":python") ? "Python worker " : "editor ") + why + ", status " + e.getStatus() + ", RSS " + e.getRss() + " KB\n");
                    if (Build.VERSION.SDK_INT>=31 && e.getReason()==android.app.ApplicationExitInfo.REASON_CRASH_NATIVE) out.write(nativeInfo(e));
                }
            }
        } catch (Exception unavailable) { android.util.Log.w("Jupiter 3D", "Exit history unavailable", unavailable); }
    }
    /** Hides the status and navigation bars. A swipe from the edge shows them for a moment. */
    private void immerse() {
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController c = getWindow().getInsetsController();
            if (c != null) { c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE); c.hide(WindowInsets.Type.systemBars()); }
        } else getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
    }
    @Override public void onWindowFocusChanged(boolean has) { super.onWindowFocusChanged(has); if (has) immerse(); }
    @Override protected void onSaveInstanceState(Bundle b) { super.onSaveInstanceState(b); b.putString("giving", giving); }
    /** An AI may go on building once Jupiter 3D is off the screen. Set by the drawing thread. */
    private volatile boolean stay;
    private boolean away;
    private final Handler hands = new Handler(Looper.getMainLooper());
    private final Runnable work = this::work;
    @Override protected void onPause() {
        // Do not block the Activity on a large project save while the GL thread pauses.
        screen.onPause();
        screen.queueEvent(Core::pause);
        away = stay;
        if (away) {
            try { startForegroundService(new Intent(this, Stay.class)); hands.postDelayed(work, 250); }
            catch (IllegalStateException | SecurityException denied) { away = false; say("Background work paused by Android."); }
        }
        super.onPause();
    }
    @Override protected void onResume() { super.onResume(); rest(); screen.onResume(); screen.post(this::immerse); }
    @Override protected void onDestroy() { if (pairing != null) pairing.dismiss(); rest(); super.onDestroy(); }
    /** The drawing thread still takes jobs while there is nothing to draw on. */
    private void work() { if (away) screen.queueEvent(() -> { final boolean on = Core.work(); hands.post(() -> { if (!away) return; if (on) hands.postDelayed(work, 250); else rest(); }); }); }
    private void rest() { away = false; hands.removeCallbacks(work); stopService(new Intent(this, Stay.class)); }
    @Override public void onBackPressed() { screen.send(() -> Core.key(2)); }

    /** Requests from the app: a word, or a word and a value after a colon. */
    private void ask(String q) {
        int i = q.indexOf(':');
        String what = i < 0 ? q : q.substring(0, i), v = i < 0 ? "" : q.substring(i + 1);
        try {
            switch (what) {
                case "open": pick(OPEN, "*/*", false); break;
                case "import": pick(IMPORT, "*/*", true); break;
                case "image": pick(IMAGE, "image/*", false); break;
                case "song": pick(SONG, "*/*", true); break;
                case "reference": pick(REFERENCE, "*/*", true); break;
                case "give":
                    giving = v;
                    startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/octet-stream").putExtra(Intent.EXTRA_TITLE, new File(v).getName()), GIVE);
                    break;
                case "pastePair": pastePairCode(); break;
                case "pairCode": showPairCode(); break;
                case "copy": ((ClipboardManager) getSystemService(CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("Jupiter 3D", v)); break;
                case "update": downloadUpdate(v); break;
                case "url": startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(v))); break;
                case "renderError": say("Drawing stopped after repeated errors. Tap to retry."); break;
                case "home": moveTaskToBack(true); break;
            }
        } catch (ActivityNotFoundException e) { say("This phone has no app for that"); }
    }
    // Own the input connection for the whole edit, independently of the GL surface.
    private android.app.AlertDialog pairing;
    // Read the clipboard only after the user taps Paste. Sending is a separate action.
    private void pastePairCode() {
        try {
            ClipboardManager manager = (ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
            ClipData clip = manager.getPrimaryClip();
            CharSequence value = clip != null && clip.getItemCount() > 0 ? clip.getItemAt(0).getText() : null;
            String code = value == null ? "" : value.toString().trim();
            if (!code.matches("[0-9a-fA-F]{32}")) {
                say("Copy a code from IMO Studio first.");
                return;
            }
            screen.send(() -> Core.pairCode(code));
            if (pairing != null) pairing.dismiss();
            say("Code loaded. Choose Send to IMO.");
        } catch (SecurityException e) { say("Clipboard unavailable. Enter the code manually."); }
    }
    private void showPairCode() {
        if (isFinishing() || isDestroyed() || pairing != null) return;
        android.widget.EditText field = new android.widget.EditText(this);
        field.setHint("32-character pair code");
        field.setSingleLine(true);
        field.setSaveEnabled(false);
        if (Build.VERSION.SDK_INT >= 26) field.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        field.setInputType(InputType.TYPE_CLASS_TEXT
                | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        field.setImeOptions(EditorInfo.IME_ACTION_DONE | EditorInfo.IME_FLAG_NO_EXTRACT_UI
                | EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        android.app.AlertDialog dialog = new android.app.AlertDialog.Builder(this)
                .setTitle("Pair with IMO Studio").setView(field)
                .setNegativeButton("Cancel", null).setNeutralButton("Paste", null)
                .setPositiveButton("Use code", null).create();
        pairing = dialog;
        dialog.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN
                | WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        dialog.setOnDismissListener(d -> { field.setText(""); pairing = null; });
        dialog.show();
        dialog.getButton(DialogInterface.BUTTON_NEUTRAL).setOnClickListener(v -> pastePairCode());
        dialog.getButton(DialogInterface.BUTTON_POSITIVE).setOnClickListener(v -> {
            String code = field.getText().toString().trim();
            if (!code.matches("[0-9a-fA-F]{32}")) {
                field.setError("Enter all 32 characters (0–9 and A–F).");
                return;
            }
            screen.send(() -> Core.pairCode(code));
            dialog.dismiss();
            say("Code loaded. Choose Send to IMO.");
        });
        field.setOnEditorActionListener((v, action, event) -> {
            if (action != EditorInfo.IME_ACTION_DONE) return false;
            dialog.getButton(DialogInterface.BUTTON_POSITIVE).performClick();
            return true;
        });
    }

    private boolean updating;
    private void downloadUpdate(String requested) {
        final String url = requested;
        if (updating) return;
        Uri source = Uri.parse(url);
        if (!"https".equals(source.getScheme()) || !"github.com".equals(source.getHost()) ||
            source.getPath() == null || !source.getPath().startsWith("/kryon67/Jupiter-3D/releases/download/") || !source.getPath().endsWith(".apk")) {
            say("Invalid update address"); return;
        }
        if (!getPackageManager().canRequestPackageInstalls()) {
            new android.app.AlertDialog.Builder(this).setTitle("Allow updates")
                .setMessage("Android requires permission to install updates from Jupiter 3D. Enable it, then tap Download update again.")
                .setPositiveButton("Settings", (d,w) -> startActivity(new Intent(android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + getPackageName()))))
                .setNegativeButton("Cancel", null).show(); return;
        }
        updating = true;
        android.app.ProgressDialog progress = new android.app.ProgressDialog(this);
        progress.setTitle("Downloading Jupiter 3D update"); progress.setMessage("Please keep the app open.");
        progress.setProgressStyle(android.app.ProgressDialog.STYLE_HORIZONTAL); progress.setMax(100); progress.setIndeterminate(true); progress.setCancelable(false); progress.show();
        new Thread(() -> {
            File apk = new File(getCacheDir(), "jupiter3d-update.apk");
            int sessionId = -1;
            android.content.pm.PackageInstaller installer = getPackageManager().getPackageInstaller();
            try {
                java.net.HttpURLConnection connection = (java.net.HttpURLConnection) new java.net.URL(url).openConnection();
                connection.setConnectTimeout(20000); connection.setReadTimeout(30000);
                try {
                    if (connection.getResponseCode() != 200) throw new IOException("Download failed");
                    long total = connection.getContentLengthLong(), count = 0;
                    try (InputStream in = connection.getInputStream(); OutputStream out = new FileOutputStream(apk)) {
                        byte[] buffer = new byte[65536]; int n;
                        while ((n = in.read(buffer)) != -1) {
                            count += n; if (count > 536870912L) throw new IOException("Update too large"); out.write(buffer, 0, n);
                            if (total > 0) { final int percent = (int)(count * 100 / total); hands.post(() -> { progress.setIndeterminate(false); progress.setProgress(percent); }); }
                        }
                    }
                    if (total > 0 && count != total) throw new IOException("Incomplete download");
                } finally { connection.disconnect(); }
                android.content.pm.PackageInfo candidate = getPackageManager().getPackageArchiveInfo(apk.getPath(), 0);
                android.content.pm.PackageInfo current = getPackageManager().getPackageInfo(getPackageName(), 0);
                if (candidate == null || !getPackageName().equals(candidate.packageName) || candidate.versionCode <= current.versionCode) throw new IOException("Invalid or older update");
                android.content.pm.PackageInstaller.SessionParams params = new android.content.pm.PackageInstaller.SessionParams(android.content.pm.PackageInstaller.SessionParams.MODE_FULL_INSTALL);
                params.setAppPackageName(getPackageName()); params.setSize(apk.length());
                sessionId = installer.createSession(params);
                try (android.content.pm.PackageInstaller.Session session = installer.openSession(sessionId); InputStream in = new FileInputStream(apk)) {
                    try (OutputStream out = session.openWrite("base.apk", 0, apk.length())) { copy(in, out); session.fsync(out); }
                    Intent callback = new Intent(this, UpdateReceiver.class);
                    int flags = PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
                    session.commit(PendingIntent.getBroadcast(this, sessionId, callback, flags).getIntentSender());
                }
            } catch (Exception e) {
                if (sessionId >= 0) try { installer.abandonSession(sessionId); } catch (Exception ignored) {}
                say("Update failed: " + e.getMessage());
            } finally { apk.delete(); hands.post(() -> { updating = false; if (!isFinishing() && !isDestroyed()) progress.dismiss(); }); }
        }).start();
    }
    private void pick(int code, String type, boolean many) {
        startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(type).putExtra(Intent.EXTRA_ALLOW_MULTIPLE, many).putExtra(Intent.EXTRA_MIME_TYPES, code == SONG ? new String[] {"audio/*", "video/*"} : code == REFERENCE ? new String[] {"image/*", "video/*"} : new String[] {type}), code);
    }
    private void say(String s) { runOnUiThread(() -> Toast.makeText(this, s, Toast.LENGTH_LONG).show()); }

    @Override protected void onActivityResult(int code, int result, Intent d) {
        if (result != RESULT_OK || d == null) return;
        final String give = giving;
        // Copying can take a while, so keep it off the main thread.
        new Thread(() -> {
            try {
                if (code == GIVE) {
                    if (give == null || d.getData() == null) return;
                    try (InputStream in = new FileInputStream(give); OutputStream out = getContentResolver().openOutputStream(d.getData(), "wt")) { copy(in, out); }
                    new File(give).delete();
                    say("Saved");
                } else if (d.getClipData() != null) { for (int i = 0; i < d.getClipData().getItemCount(); i++) take(code, d.getClipData().getItemAt(i).getUri()); }
                else if (d.getData() != null) take(code, d.getData());
            } catch (IOException | RuntimeException e) { say("Couldn't use that file"); }
        }).start();
    }
    private void take(int code, Uri u) throws IOException {
        String name = "file";
        try (Cursor c = getContentResolver().query(u, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) { if (c != null && c.moveToFirst() && c.getString(0) != null) name = c.getString(0); }
        // The name comes from another app, so keep only a plain file name.
        name = name.replaceAll("[/\\\\\\x00-\\x1f]", "_");
        if (name.startsWith(".")) name = "_" + name;
        if (code == OPEN && !name.toLowerCase().endsWith(".real")) { say("Pick a .real project. Use Import for other models"); return; }
        File to = new File(code == OPEN ? projects : scratch, name);
        for (int i = 2; code == OPEN && to.exists(); i++) to = new File(projects, name.substring(0, name.length() - 5) + " " + i + ".real");
        try (InputStream in = getContentResolver().openInputStream(u); OutputStream out = new FileOutputStream(to)) { copy(in, out); }
        final String path = to.getPath();
        screen.send(() -> Core.picked(code == OPEN ? "open" : code == IMAGE ? "image" : code == SONG ? "song" : code == REFERENCE ? "reference" : "import", path));
    }
    private static void copy(InputStream in, OutputStream out) throws IOException {
        byte[] b = new byte[1 << 16];
        for (int n; (n = in.read(b)) > 0; ) out.write(b, 0, n);
    }

    private final class Screen extends GLSurfaceView implements GLSurfaceView.Renderer {
        private final Handler main = new Handler(Looper.getMainLooper());
        private final Runnable tick = this::requestRender;
        private float w = 1, h = 1, l, t, r, b;
        private boolean typing;

        Screen() {
            super(MainActivity.this);
            setEGLContextClientVersion(3);
            setEGLConfigChooser(8, 8, 8, 0, 0, 0);
            setPreserveEGLContextOnPause(true);
            setFocusable(true);
            setFocusableInTouchMode(true);
            setRenderer(this);
            setRenderMode(RENDERMODE_WHEN_DIRTY);
        }
        void send(Runnable x) { queueEvent(x); requestRender(); }
        private void size() { final float a = w, c = h, s = getResources().getDisplayMetrics().density, l = this.l, t = this.t, r = this.r, b = this.b; send(() -> Core.resize(a, c, s, l, t, r, b)); }

        @Override public WindowInsets onApplyWindowInsets(WindowInsets i) {
            if (Build.VERSION.SDK_INT >= 30) {
                Insets a = i.getInsets(WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                l = a.left; t = a.top; r = a.right; b = a.bottom;
                if (!i.isVisible(WindowInsets.Type.ime()) && i.isVisible(WindowInsets.Type.systemBars())) post(MainActivity.this::immerse);
                size();
            }
            return i;
        }
        @Override public void onSurfaceCreated(GL10 gl, EGLConfig c) { Core.start(); }
        @Override public void onSurfaceChanged(GL10 gl, int a, int c) { post(() -> { w = a; h = c; size(); }); Core.resize(a, c, getResources().getDisplayMetrics().density, l, t, r, b); }
        @Override public void onDrawFrame(GL10 gl) {
            int f = Core.frame();
            for (String q; (q = Core.ask()) != null; ) { final String s = q; main.post(() -> MainActivity.this.ask(s)); }
            if (((f & 2048) != 0) != stay) {
                stay = !stay;
                // Android shows that Jupiter 3D is working in the background only if it may send notifications.
                if (stay && Build.VERSION.SDK_INT >= 33) main.post(() -> { if (checkSelfPermission("android.permission.POST_NOTIFICATIONS") != android.content.pm.PackageManager.PERMISSION_GRANTED) requestPermissions(new String[] {"android.permission.POST_NOTIFICATIONS"}, 9); });
            }
            boolean want = (f & 1024) != 0;
            if (want != typing) { typing = want; main.post(() -> keyboard(want)); }
            int wait = f & 1023;
            if (wait == 0) requestRender(); else { main.removeCallbacks(tick); main.postDelayed(tick, wait); }
        }
        private void keyboard(boolean on) {
            InputMethodManager m = (InputMethodManager) getSystemService(INPUT_METHOD_SERVICE);
            if (on) { requestFocus(); m.restartInput(this); m.showSoftInput(this, 0); } else m.hideSoftInputFromWindow(getWindowToken(), 0);
        }
        @Override public boolean onTouchEvent(MotionEvent e) {
            int a = e.getActionMasked(), i = e.getActionIndex();
            if (a == MotionEvent.ACTION_MOVE) { for (int k = 0; k < e.getPointerCount(); k++) touch(1, e.getPointerId(k), e.getX(k), e.getY(k)); }
            else if (a == MotionEvent.ACTION_DOWN || a == MotionEvent.ACTION_POINTER_DOWN) touch(0, e.getPointerId(i), e.getX(i), e.getY(i));
            else if (a == MotionEvent.ACTION_UP || a == MotionEvent.ACTION_POINTER_UP) {
                touch(2, e.getPointerId(i), e.getX(i), e.getY(i));
                // The keyboard may have been put away while a field was still being edited.
                if (typing) main.postDelayed(() -> { if (typing) keyboard(true); }, 80);
            }
            else if (a == MotionEvent.ACTION_CANCEL) for (int k = 0; k < e.getPointerCount(); k++) touch(3, e.getPointerId(k), e.getX(k), e.getY(k));
            return true;
        }
        private void touch(int phase, int id, float x, float y) { send(() -> Core.touch(phase, id, x, y)); }

        @Override public boolean onCheckIsTextEditor() { return typing; }
        @Override public InputConnection onCreateInputConnection(EditorInfo o) {
            o.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD;
            o.imeOptions = EditorInfo.IME_ACTION_DONE | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN;
            return new BaseInputConnection(this, false) {
                private String part = "";
                private void put(String s) {
                    final int n = part.codePointCount(0, part.length());
                    send(() -> { for (int i = 0; i < n; i++) Core.key(0); if (!s.isEmpty()) Core.text(s); });
                }
                @Override public boolean commitText(CharSequence s, int c) { put(s.toString()); part = ""; return true; }
                @Override public boolean setComposingText(CharSequence s, int c) { put(s.toString()); part = s.toString(); return true; }
                @Override public boolean finishComposingText() { part = ""; return true; }
                @Override public boolean deleteSurroundingText(int before, int after) { send(() -> { for (int i = 0; i < before; i++) Core.key(0); }); return true; }
                @Override public boolean performEditorAction(int a) { send(() -> Core.key(1)); return true; }
            };
        }
        @Override public boolean onKeyDown(int k, KeyEvent e) {
            if (k == KeyEvent.KEYCODE_DEL) { send(() -> Core.key(0)); return true; }
            if (k == KeyEvent.KEYCODE_ENTER) { send(() -> Core.key(1)); return true; }
            int c = e.getUnicodeChar();
            if (c > 31) { send(() -> Core.text(new String(Character.toChars(c)))); return true; }
            return super.onKeyDown(k, e);
        }
    }
}
