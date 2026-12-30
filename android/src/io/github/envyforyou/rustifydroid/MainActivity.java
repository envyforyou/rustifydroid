package io.github.envyforyou.rustifydroid;

import android.app.NativeActivity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.app.PendingIntent;
import android.content.pm.PackageManager;
import android.content.pm.PackageInstaller;
import android.database.Cursor;
import android.provider.DocumentsContract;
import android.provider.Settings;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.DisplayCutout;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.inputmethod.InputMethodManager;
import android.view.inputmethod.BaseInputConnection;
import android.text.Editable;
import android.text.InputType;
import android.text.Spannable;
import android.text.TextWatcher;
import android.widget.EditText;
import android.widget.Toast;
import java.util.Locale;
import java.util.Arrays;
import java.util.HashSet;
import java.util.Set;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;
import java.util.concurrent.atomic.AtomicInteger;

public class MainActivity extends NativeActivity {
    static {
        System.loadLibrary("rustify");
    }

    private static final int REQ_NOTIFICATIONS = 1001;
    private static final int REQ_MUSIC_FOLDER = 1002;
    private static final int REQ_DOWNLOAD_FOLDER = 1003;
    private static final int REQ_INSTALL_PERMISSION = 1004;
    private static final AtomicInteger MEDIA_COMMAND = new AtomicInteger();
    private static volatile boolean playbackServiceStarted = false;
    private final float[] insetsDp = new float[4]; // top, bottom, left, right
    private final Handler mainHandler = new Handler(Looper.getMainLooper());
    private EditText imeInput;
    private String imeCommitted = "";
    private boolean suppressImeWatcher;
    private final Object musicPickLock = new Object();
    private volatile boolean musicPickFinished;
    private volatile String musicPickResult;
    private static final Set<String> AUDIO_EXTENSIONS = new HashSet<String>(Arrays.asList(
        "mp3", "flac", "ogg", "oga", "wav", "m4a", "aac"
    ));

    private static native void nativeImeText(String removed, String text);

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        enableEdgeToEdge();
        installImeInput();
        trackInsets();
        requestNotificationPermissionIfNeeded();
    }

    private void installImeInput() {
        View content = findViewById(android.R.id.content);
        if (!(content instanceof ViewGroup)) return;
        imeInput = new EditText(this);
        imeInput.setSingleLine(true);
        imeInput.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_AUTO_CORRECT);
        imeInput.setAlpha(0f);
        imeInput.setBackgroundColor(android.graphics.Color.TRANSPARENT);
        imeInput.setTextColor(android.graphics.Color.TRANSPARENT);
        imeInput.setHintTextColor(android.graphics.Color.TRANSPARENT);
        imeInput.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        imeInput.setFocusable(true);
        imeInput.setFocusableInTouchMode(true);
        ((ViewGroup) content).addView(imeInput,
                new ViewGroup.LayoutParams(1, 1));
        imeInput.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
            @Override public void onTextChanged(CharSequence s, int start, int before, int count) {}
            @Override public void afterTextChanged(Editable editable) {
                if (suppressImeWatcher) return;
                int composingStart = BaseInputConnection.getComposingSpanStart(editable);
                int composingEnd = BaseInputConnection.getComposingSpanEnd(editable);
                boolean composing = composingStart >= 0 && composingEnd >= composingStart;

                String current = editable.toString();
                int common = 0;
                int limit = Math.min(imeCommitted.length(), current.length());
                while (common < limit && imeCommitted.charAt(common) == current.charAt(common)) common++;
                if (common > 0 && common < imeCommitted.length()
                        && Character.isHighSurrogate(imeCommitted.charAt(common - 1))) common--;
                int suffix = 0;
                while (suffix < imeCommitted.length() - common
                        && suffix < current.length() - common
                        && imeCommitted.charAt(imeCommitted.length() - 1 - suffix)
                                == current.charAt(current.length() - 1 - suffix)) suffix++;
                if (suffix > 0
                        && (Character.isLowSurrogate(imeCommitted.charAt(imeCommitted.length() - suffix))
                            || Character.isLowSurrogate(current.charAt(current.length() - suffix)))) suffix--;
                String removed = imeCommitted.substring(common, imeCommitted.length() - suffix);
                String inserted = current.substring(common, current.length() - suffix);
                if (composing) {
                    // Gboard may keep a composing span while deleting committed text. Forward
                    // those removals so Rust's visible search field stays in sync, but keep
                    // unfinished composition text inside Android until it is committed.
                    if (!removed.isEmpty() && current.length() < imeCommitted.length()) {
                        nativeImeText(removed, "");
                        imeCommitted = current;
                    }
                    return;
                }
                if (!removed.isEmpty() || !inserted.isEmpty()) {
                    nativeImeText(removed, inserted);
                }
                imeCommitted = current;
            }
        });
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            enableEdgeToEdge();
        }
    }

    @SuppressWarnings("deprecation")
    private void enableEdgeToEdge() {
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(false);
        } else {
            View decor = getWindow().getDecorView();
            decor.setSystemUiVisibility(
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
            );
        }
    }

    @SuppressWarnings("deprecation")
    private void trackInsets() {
        final View decor = getWindow().getDecorView();
        decor.setOnApplyWindowInsetsListener(new View.OnApplyWindowInsetsListener() {
            @Override
            public WindowInsets onApplyWindowInsets(View v, WindowInsets wi) {
                float density = getResources().getDisplayMetrics().density;
                if (density <= 0f) density = 1f;
                int top, bottom, left, right;
                if (Build.VERSION.SDK_INT >= 30) {
                    Insets sys = wi.getInsets(
                        WindowInsets.Type.systemBars()
                        | WindowInsets.Type.displayCutout()
                        | WindowInsets.Type.ime()
                    );
                    top = sys.top;
                    bottom = sys.bottom;
                    left = sys.left;
                    right = sys.right;
                } else {
                    top = wi.getSystemWindowInsetTop();
                    bottom = wi.getSystemWindowInsetBottom();
                    left = wi.getSystemWindowInsetLeft();
                    right = wi.getSystemWindowInsetRight();
                    if (Build.VERSION.SDK_INT >= 28) {
                        DisplayCutout cutout = wi.getDisplayCutout();
                        if (cutout != null) {
                            top = Math.max(top, cutout.getSafeInsetTop());
                            bottom = Math.max(bottom, cutout.getSafeInsetBottom());
                            left = Math.max(left, cutout.getSafeInsetLeft());
                            right = Math.max(right, cutout.getSafeInsetRight());
                        }
                    }
                }
                synchronized (insetsDp) {
                    insetsDp[0] = top / density;
                    insetsDp[1] = bottom / density;
                    insetsDp[2] = left / density;
                    insetsDp[3] = right / density;
                }
                return v.onApplyWindowInsets(wi);
            }
        });
        if (Build.VERSION.SDK_INT >= 20) {
            decor.requestApplyInsets();
        }
    }

    private void requestNotificationPermissionIfNeeded() {
        if (Build.VERSION.SDK_INT >= 33) {
            if (checkSelfPermission("android.permission.POST_NOTIFICATIONS")
                    != PackageManager.PERMISSION_GRANTED) {
                requestPermissions(new String[]{"android.permission.POST_NOTIFICATIONS"}, REQ_NOTIFICATIONS);
            }
        }
    }

    public float[] getInsets() {
        synchronized (insetsDp) {
            return new float[]{insetsDp[0], insetsDp[1], insetsDp[2], insetsDp[3]};
        }
    }

    public String getLocale() {
        Locale loc = Locale.getDefault();
        return loc != null ? loc.toLanguageTag() : "en-US";
    }

    /** Lets the user import a directory of local music for offline playback. */
    @SuppressWarnings("deprecation")
    public String pickMusicFolder() {
        synchronized (musicPickLock) {
            musicPickFinished = false;
            musicPickResult = null;
            mainHandler.post(new Runnable() {
                @Override public void run() {
                    try {
                        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
                        intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                            | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
                        startActivityForResult(intent, REQ_MUSIC_FOLDER);
                    } catch (Exception ignored) {
                        finishMusicPick(null);
                    }
                }
            });
            long deadline = System.currentTimeMillis() + 300000L;
            while (!musicPickFinished && System.currentTimeMillis() < deadline) {
                try { musicPickLock.wait(1000L); }
                catch (InterruptedException e) { Thread.currentThread().interrupt(); return null; }
            }
            return musicPickFinished ? musicPickResult : null;
        }
    }

    /** Lets the user choose where locally owned audio files should be copied. */
    @SuppressWarnings("deprecation")
    public String pickDownloadFolder() {
        synchronized (musicPickLock) {
            musicPickFinished = false;
            musicPickResult = null;
            mainHandler.post(new Runnable() {
                @Override public void run() {
                    try {
                        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
                        intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                            | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                            | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
                        startActivityForResult(intent, REQ_DOWNLOAD_FOLDER);
                    } catch (Exception ignored) { finishMusicPick(null); }
                }
            });
            long deadline = System.currentTimeMillis() + 300000L;
            while (!musicPickFinished && System.currentTimeMillis() < deadline) {
                try { musicPickLock.wait(1000L); }
                catch (InterruptedException e) { Thread.currentThread().interrupt(); return null; }
            }
            return musicPickFinished ? musicPickResult : null;
        }
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == REQ_DOWNLOAD_FOLDER) {
            if (resultCode != RESULT_OK || data == null || data.getData() == null) {
                finishMusicPick(null);
                return;
            }
            Uri destination = data.getData();
            try {
                int flags = data.getFlags() & (Intent.FLAG_GRANT_READ_URI_PERMISSION
                    | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
                getContentResolver().takePersistableUriPermission(destination, flags);
            } catch (Exception ignored) { }
            finishMusicPick(destination.toString());
            return;
        }
        if (requestCode != REQ_MUSIC_FOLDER) return;
        if (resultCode != RESULT_OK || data == null || data.getData() == null) {
            finishMusicPick(null);
            return;
        }
        final Uri tree = data.getData();
        try {
            int flags = data.getFlags() & (Intent.FLAG_GRANT_READ_URI_PERMISSION
                | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
            getContentResolver().takePersistableUriPermission(tree, flags & Intent.FLAG_GRANT_READ_URI_PERMISSION);
        } catch (Exception ignored) { }
        new Thread(new Runnable() {
            @Override public void run() {
                String imported = null;
                try {
                    File appFiles = getExternalFilesDir(null);
                    File root = new File(appFiles != null ? appFiles : getFilesDir(), "ImportedMusic");
                    if (!root.isDirectory() && !root.mkdirs()) throw new java.io.IOException("Cannot create import folder");
                    String name = DocumentsContract.getTreeDocumentId(tree).replace(':', '_').replace('/', '_');
                    if (name.length() == 0) name = "Music";
                    File destination = new File(root, name);
                    if (!destination.isDirectory() && !destination.mkdirs()) throw new java.io.IOException("Cannot create music folder");
                    copyMusicTree(tree, DocumentsContract.getTreeDocumentId(tree), destination);
                    imported = destination.getAbsolutePath();
                } catch (Exception ignored) { }
                finishMusicPick(imported);
            }
        }, "rustify-music-import").start();
    }

    private void finishMusicPick(String path) {
        synchronized (musicPickLock) {
            musicPickResult = path;
            musicPickFinished = true;
            musicPickLock.notifyAll();
        }
    }

    private void copyMusicTree(Uri tree, String documentId, File destination) throws Exception {
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, documentId);
        Cursor cursor = getContentResolver().query(children,
            new String[]{DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_MIME_TYPE}, null, null, null);
        if (cursor == null) return;
        try {
            while (cursor.moveToNext()) {
                String id = cursor.getString(0);
                String name = cursor.getString(1);
                String mime = cursor.getString(2);
                Uri child = DocumentsContract.buildDocumentUriUsingTree(tree, id);
                if (DocumentsContract.Document.MIME_TYPE_DIR.equals(mime)) {
                    File sub = new File(destination, safeName(name));
                    if (sub.isDirectory() || sub.mkdirs()) copyMusicTree(tree, id, sub);
                } else if (isAudioName(name)) {
                    File out = new File(destination, safeName(name));
                    try (InputStream in = getContentResolver().openInputStream(child);
                         FileOutputStream stream = new FileOutputStream(out)) {
                        if (in == null) continue;
                        byte[] buffer = new byte[65536];
                        int count;
                        while ((count = in.read(buffer)) >= 0) stream.write(buffer, 0, count);
                    }
                }
            }
        } finally { cursor.close(); }
    }

    private static boolean isAudioName(String name) {
        int dot = name == null ? -1 : name.lastIndexOf('.');
        return dot >= 0 && AUDIO_EXTENSIONS.contains(name.substring(dot + 1).toLowerCase(Locale.ROOT));
    }

    private static String safeName(String name) {
        String safe = name == null ? "Music" : name.replaceAll("[\\\\/:*?\"<>|]", "_").trim();
        return safe.length() == 0 || safe.equals(".") || safe.equals("..") ? "Music" : safe;
    }

    /** Copies only filesystem paths already in Rustify's local music library. */
    public boolean copyLocalFilesToTree(String treeText, String[] paths) {
        if (treeText == null || paths == null) return false;
        Uri tree = Uri.parse(treeText);
        try {
            String rootId = DocumentsContract.getTreeDocumentId(tree);
            Uri parent = DocumentsContract.buildDocumentUriUsingTree(tree, rootId);
            ContentResolver resolver = getContentResolver();
            boolean allCopied = true;
            for (String sourcePath : paths) {
                if (sourcePath == null || sourcePath.length() == 0) { allCopied = false; continue; }
                File source = new File(sourcePath);
                if (!source.isFile()) { allCopied = false; continue; }
                String name = safeName(source.getName());
                String mime = getContentResolver().getType(Uri.fromFile(source));
                if (mime == null) mime = "application/octet-stream";
                Uri created = DocumentsContract.createDocument(resolver, parent, mime, name);
                if (created == null) { allCopied = false; continue; }
                try (InputStream in = new java.io.FileInputStream(source);
                     java.io.OutputStream out = resolver.openOutputStream(created, "w")) {
                    if (out == null) { allCopied = false; continue; }
                    byte[] buffer = new byte[65536];
                    int count;
                    while ((count = in.read(buffer)) >= 0) out.write(buffer, 0, count);
                    out.flush();
                } catch (Exception e) {
                    try { DocumentsContract.deleteDocument(resolver, created); } catch (Exception ignored) { }
                    allCopied = false;
                }
            }
            return allCopied;
        } catch (Exception ignored) { return false; }
    }

    public void openUrl(final String url) {
        if (url == null || !(url.startsWith("https://") || url.startsWith("http://"))) {
            return;
        }
        mainHandler.post(new Runnable() {
            @Override
            public void run() {
                try {
                    Intent intent = new Intent(Intent.ACTION_VIEW, Uri.parse(url));
                    intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                    startActivity(intent);
                } catch (Exception ignored) {
                }
            }
        });
    }

    /** Copies a verified APK into a PackageInstaller session off the UI thread. */
    public int stageApk(String apkPath) {
        File apk = new File(apkPath == null ? "" : apkPath);
        PackageInstaller installer = getPackageManager().getPackageInstaller();
        PackageInstaller.Session session = null;
        int sessionId = -1;
        try {
            if (!apk.isFile() || apk.length() == 0) return -1;
            PackageInstaller.SessionParams params =
                new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
            sessionId = installer.createSession(params);
            session = installer.openSession(sessionId);
            try (InputStream in = new FileInputStream(apk);
                 OutputStream out = session.openWrite("base.apk", 0, apk.length())) {
                byte[] buffer = new byte[65536];
                int count;
                while ((count = in.read(buffer)) != -1) out.write(buffer, 0, count);
                session.fsync(out);
            }
            session.close();
            session = null;
            return sessionId;
        } catch (Exception e) {
            if (session != null) {
                try { session.abandon(); } catch (Exception ignored) { }
            } else if (sessionId >= 0) {
                try { installer.abandonSession(sessionId); } catch (Exception ignored) { }
            }
            return -1;
        } finally {
            if (session != null) {
                try { session.close(); } catch (Exception ignored) { }
            }
            if (apk.exists()) apk.delete();
        }
    }

    /** Returns 1 when install-source permission is needed, or 2 when installation starts. */
    public int installApk(int sessionId) {
        if (Build.VERSION.SDK_INT >= 26 && !getPackageManager().canRequestPackageInstalls()) {
            mainHandler.post(new Runnable() {
                @Override
                public void run() {
                    try {
                        Intent settings = new Intent(
                            Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                            Uri.parse("package:" + getPackageName())
                        );
                        startActivityForResult(settings, REQ_INSTALL_PERMISSION);
                    } catch (Exception e) {
                        Toast.makeText(MainActivity.this, "Couldn't open install permission settings",
                            Toast.LENGTH_LONG).show();
                    }
                }
            });
            return 1;
        }
        PackageInstaller.Session session = null;
        try {
            PackageInstaller installer = getPackageManager().getPackageInstaller();
            session = installer.openSession(sessionId);
            Intent status = new Intent(this, InstallStatusReceiver.class);
            int flags = PendingIntent.FLAG_UPDATE_CURRENT;
            if (Build.VERSION.SDK_INT >= 31) flags |= PendingIntent.FLAG_MUTABLE;
            PendingIntent callback = PendingIntent.getBroadcast(this, sessionId, status, flags);
            session.commit(callback.getIntentSender());
            return 2;
        } catch (Exception e) {
            return 0;
        } finally {
            if (session != null) {
                try { session.close(); } catch (Exception ignored) { }
            }
        }
    }

    public void abandonApkUpdate(int sessionId) {
        try {
            getPackageManager().getPackageInstaller().abandonSession(sessionId);
        } catch (Exception ignored) {
        }
    }

    public void setClipboard(final String text) {
        final String value = text != null ? text : "";
        mainHandler.post(new Runnable() {
            @Override
            public void run() {
                try {
                    ClipboardManager cm = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
                    if (cm != null) {
                        cm.setPrimaryClip(ClipData.newPlainText("Rustify", value));
                    }
                } catch (Exception ignored) {
                }
            }
        });
    }

    public String getClipboard() {
        final AtomicReference<String> out = new AtomicReference<String>("");
        final CountDownLatch latch = new CountDownLatch(1);
        Runnable read = new Runnable() {
            @Override
            public void run() {
                try {
                    ClipboardManager cm = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
                    if (cm != null && cm.hasPrimaryClip()) {
                        ClipData clip = cm.getPrimaryClip();
                        if (clip != null && clip.getItemCount() > 0) {
                            CharSequence cs = clip.getItemAt(0).coerceToText(MainActivity.this);
                            if (cs != null) {
                                out.set(cs.toString());
                            }
                        }
                    }
                } catch (Exception ignored) {
                } finally {
                    latch.countDown();
                }
            }
        };
        if (Looper.myLooper() == Looper.getMainLooper()) {
            read.run();
        } else {
            mainHandler.post(read);
            try {
                latch.await(250, TimeUnit.MILLISECONDS);
            } catch (InterruptedException ignored) {
                Thread.currentThread().interrupt();
            }
        }
        return out.get();
    }

    @SuppressWarnings("deprecation")
    public void setKeyboard(final boolean show) {
        mainHandler.post(new Runnable() {
            @Override
            public void run() {
                try {
                    InputMethodManager imm = (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
                    View view = show && imeInput != null ? imeInput : getWindow().getDecorView();
                    if (imm == null || view == null) return;
                    if (show) {
                        view.requestFocus();
                        imm.showSoftInput(view, InputMethodManager.SHOW_IMPLICIT);
                    } else {
                        imm.hideSoftInputFromWindow(view.getWindowToken(), 0);
                        getWindow().getDecorView().requestFocus();
                    }
                } catch (Exception ignored) {
                }
            }
        });
    }

    public void setImeInputText(final String text, final int cursor) {
        mainHandler.post(new Runnable() {
            @Override public void run() {
                if (imeInput == null) return;
                String value = text != null ? text : "";
                suppressImeWatcher = true;
                imeInput.setText(value);
                imeInput.setSelection(Math.max(0, Math.min(cursor, imeInput.length())));
                imeCommitted = value;
                suppressImeWatcher = false;
            }
        });
    }

    public void setPlaybackState(final boolean active, final boolean playing, final String title, final String artist,
                                 final long positionMs, final long durationMs) {
        mainHandler.post(new Runnable() {
            @Override
            public void run() {
                try {
                    Intent intent = new Intent(MainActivity.this, PlaybackService.class);
                    intent.putExtra(PlaybackService.EXTRA_ACTIVE, active);
                    intent.putExtra(PlaybackService.EXTRA_PLAYING, playing);
                    intent.putExtra(PlaybackService.EXTRA_TITLE, title != null ? title : "");
                    intent.putExtra(PlaybackService.EXTRA_ARTIST, artist != null ? artist : "");
                    intent.putExtra(PlaybackService.EXTRA_POSITION, positionMs);
                    intent.putExtra(PlaybackService.EXTRA_DURATION, durationMs);
                    if (active) {
                        if (!playbackServiceStarted) {
                            if (Build.VERSION.SDK_INT >= 26) {
                                startForegroundService(intent);
                            } else {
                                startService(intent);
                            }
                            playbackServiceStarted = true;
                        } else {
                            // The service is already foreground; plain updates do not
                            // need another startForegroundService handshake.
                            startService(intent);
                        }
                    } else {
                        playbackServiceStarted = false;
                        stopService(intent);
                    }
                } catch (Exception ignored) {
                }
            }
        });
    }

    public void setPlaybackArtwork(final byte[] artwork) {
        if (artwork == null) return;
        mainHandler.post(new Runnable() {
            @Override
            public void run() {
                try {
                    Intent intent = new Intent(MainActivity.this, PlaybackService.class);
                    intent.setAction(PlaybackService.ACTION_ARTWORK);
                    intent.putExtra(PlaybackService.EXTRA_ARTWORK, artwork);
                    startService(intent);
                } catch (Exception ignored) {
                }
            }
        });
    }

    public void setPlaybackArtworkUrl(final String url) {
        if (url == null || url.isEmpty()) return;
        mainHandler.post(new Runnable() {
            @Override
            public void run() {
                try {
                    Intent intent = new Intent(MainActivity.this, PlaybackService.class);
                    intent.setAction(PlaybackService.ACTION_ARTWORK_URL);
                    intent.putExtra(PlaybackService.EXTRA_ARTWORK_URL, url);
                    startService(intent);
                } catch (Exception ignored) {
                }
            }
        });
    }

    public static void clearPlaybackServiceStarted() {
        playbackServiceStarted = false;
    }

    public static void queueMediaCommand(int command) {
        MEDIA_COMMAND.set(command);
    }

    public int takeMediaCommand() {
        return MEDIA_COMMAND.getAndSet(0);
    }
}
