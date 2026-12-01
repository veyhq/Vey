package app.vey;

import android.app.Activity;
import android.app.PendingIntent;
import android.content.ContentValues;
import android.content.Intent;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.SurfaceTexture;
import android.media.MediaPlayer;
import android.media.MediaMetadata;
import android.media.MediaScannerConnection;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.media.PlaybackParams;
import android.net.Uri;
import android.os.Environment;
import android.provider.MediaStore;
import android.view.Surface;
import android.view.TextureView;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import org.json.JSONObject;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.concurrent.ConcurrentLinkedQueue;

/** Small platform surfaces. Rust owns credentials, requests, audio and lyric parsing. */
public final class VeyBridge {
    private static final ConcurrentLinkedQueue<String> messages = new ConcurrentLinkedQueue<>();
    private static final ConcurrentLinkedQueue<String> mediaMessages = new ConcurrentLinkedQueue<>();
    private static TextureView texture;
    private static MediaPlayer player;
    private static Surface surface;
    private static JSONObject videoState;
    private static String videoUrl = "";
    private static boolean prepared, failed;
    private static boolean windowVisible=true;
    private static boolean videoReportedFailure;
    private static MediaSession mediaSession;
    private static boolean playbackServiceStarted;

    public static String poll() { String value=messages.poll(); return value==null ? "" : value; }
    public static String mediaPoll() { String value=mediaMessages.poll(); return value==null ? "" : value; }
    /** Shared queue consumed by src/android.rs through mediaPoll(). */
    public static void postMediaAction(String action, long positionMs) {
        if ("seek".equals(action)) {
            mediaMessages.offer("{\"action\":\"seek\",\"position\":" + Math.max(0, positionMs) + "}");
        } else if ("play".equals(action) || "pause".equals(action)
                || "next".equals(action) || "previous".equals(action)) {
            mediaMessages.offer("{\"action\":\"" + action + "\"}");
        }
    }
    /** Copy a finished download into the shared `Music/Vey` collection and index
     *  it. App-external files need no storage permission on API 19+, expose a
     *  real filesystem path to the native decoder, and MediaScanner makes
     *  them visible to the Music library and other players. API 29+ writes the
     *  row directly through MediaStore, so the file lands in shared storage
     *  where file managers and other players can see it; older releases fall
     *  back to app-external storage plus a scanner pass. */
    public static String publishAudio(Activity activity, String source, String fileName, String mime, String title, String artist, String album) {
        if (android.os.Build.VERSION.SDK_INT >= 29) {
            String shared = publishToMediaStore(activity, source, fileName, mime, title, artist, album);
            if (shared != null) return shared;
        }
        try {
            File base=activity.getExternalFilesDir(Environment.DIRECTORY_MUSIC);
            if(base==null)base=new File(activity.getFilesDir(),"Music");
            File dir=new File(base,"Vey");
            if(!dir.isDirectory()&&!dir.mkdirs())return "error:Cannot create the Vey music folder";
            File target=new File(dir,fileName);
            File stage=new File(dir,fileName+".part");
            try(InputStream in=new FileInputStream(source);OutputStream out=new FileOutputStream(stage)){
                copy(in,out);
            }
            if(target.exists()&&!target.delete()){
                stage.delete();
                return "error:Cannot replace the existing download";
            }
            if(!stage.renameTo(target)){
                stage.delete();
                return "error:Cannot publish the download";
            }
            MediaScannerConnection.scanFile(activity,new String[]{target.getAbsolutePath()},new String[]{mime},null);
            return "ok:"+target.getAbsolutePath();
        }catch(Exception e){
            return "error:"+e.getClass().getSimpleName()+": "+e.getMessage();
        }
    }
    /** Insert into the primary external volume's music collection.
     *  Returns null on any failure so the caller can use the legacy path. */
    private static String publishToMediaStore(Activity activity, String source, String fileName, String mime, String title, String artist, String album) {
        android.content.ContentResolver resolver=activity.getContentResolver();
        Uri collection=MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY);
        ContentValues values=new ContentValues();
        values.put(MediaStore.Audio.Media.DISPLAY_NAME,fileName);
        values.put(MediaStore.Audio.Media.MIME_TYPE,mime);
        values.put(MediaStore.Audio.Media.TITLE,title);
        values.put(MediaStore.Audio.Media.ARTIST,artist);
        values.put(MediaStore.Audio.Media.ALBUM,album);
        values.put(MediaStore.Audio.Media.RELATIVE_PATH,Environment.DIRECTORY_MUSIC+"/Vey");
        values.put(MediaStore.Audio.Media.IS_PENDING,1);
        Uri item=null;
        boolean published=false;
        try {
            item=resolver.insert(collection,values);
            if(item==null)return null;
            InputStream in=new FileInputStream(source);
            try {
                OutputStream out=resolver.openOutputStream(item);
                if(out==null)return null;
                copy(in,out);
                out.close();
            } finally {
                in.close();
            }
            ContentValues done=new ContentValues();
            done.put(MediaStore.Audio.Media.IS_PENDING,0);
            resolver.update(item,done,null,null);
            String path=dataPath(resolver,item);
            if(path==null||path.isEmpty())return null;
            published=true;
            return "ok:"+path;
        } catch(Exception e) {
            return null;
        } finally {
            // A pending row the user cannot see would stay half-written forever.
            if(!published&&item!=null) {
                try{resolver.delete(item,null,null);}catch(Exception ignored){}
            }
        }
    }
    private static String dataPath(android.content.ContentResolver resolver, Uri item) {
        Cursor cursor=null;
        try {
            cursor=resolver.query(item,new String[]{MediaStore.Audio.Media.DATA},null,null,null);
            if(cursor!=null&&cursor.moveToFirst()) {
                int index=cursor.getColumnIndex(MediaStore.Audio.Media.DATA);
                if(index>=0)return cursor.getString(index);
            }
        } catch(Exception ignored) {
        } finally {
            if(cursor!=null)cursor.close();
        }
        return null;
    }
    /** Android 13+ hides the media notification until the user grants it. */
    public static boolean requestNotificationPermission(Activity activity) {
        if(android.os.Build.VERSION.SDK_INT<33)return true;
        try {
            if(activity.checkSelfPermission("android.permission.POST_NOTIFICATIONS")==0)return true;
            activity.requestPermissions(new String[]{"android.permission.POST_NOTIFICATIONS"},4102);
            return false;
        } catch(Exception e) {
            return false;
        }
    }
    /** Without a session activity, tapping the media notification does nothing. */
    public static void setSessionActivity(Activity activity, String action) {
        if(mediaSession==null)return;
        try {
            Intent intent=new Intent(activity,activity.getClass());
            intent.setAction(action==null||action.isEmpty()?Intent.ACTION_MAIN:action);
            intent.setFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP|Intent.FLAG_ACTIVITY_CLEAR_TOP);
            PendingIntent pending=PendingIntent.getActivity(activity,0,intent,PendingIntent.FLAG_UPDATE_CURRENT|PendingIntent.FLAG_IMMUTABLE);
            mediaSession.setSessionActivity(pending);
        } catch(Exception ignored) {
        }
    }
    private static void copy(InputStream in,OutputStream out) throws IOException {
        byte[] buffer=new byte[8192];
        int read;
        while((read=in.read(buffer))>0)out.write(buffer,0,read);
    }
    public static void call(Activity activity, String method, String payload) {
        try {
            if (method.equals("video")) video(activity,new JSONObject(payload));
            else if (method.equals("media")) media(activity,new JSONObject(payload));
            else if (method.equals("shutdown")) {
                closeVideo();
                stopPlaybackService(activity);
                if(mediaSession!=null){mediaSession.setActive(false);mediaSession.release();mediaSession=null;}
            }
        } catch (Exception e) {
            failed=true; if(texture!=null)texture.setVisibility(View.INVISIBLE);
        }
    }
    private static void media(Activity activity, JSONObject data) {
        if(mediaSession==null) {
            mediaSession=new MediaSession(activity,"Vey");
            mediaSession.setFlags(MediaSession.FLAG_HANDLES_MEDIA_BUTTONS|MediaSession.FLAG_HANDLES_TRANSPORT_CONTROLS);
            mediaSession.setCallback(new MediaSession.Callback(){
                @Override public void onPlay(){postMediaAction("play", 0);}
                @Override public void onPause(){postMediaAction("pause", 0);}
                @Override public void onSkipToNext(){postMediaAction("next", 0);}
                @Override public void onSkipToPrevious(){postMediaAction("previous", 0);}
                @Override public void onSeekTo(long position){postMediaAction("seek", position);}
            });
        }
        String title=data.optString("title","Vey"), artist=data.optString("artist"), album=data.optString("album");
        long duration=Math.max(0,(long)(data.optDouble("duration",0)*1000));
        long position=Math.max(0,(long)(data.optDouble("position",0)*1000));
        boolean playing=data.optBoolean("playing",false), active=data.optBoolean("active",false);
        if (!active) {
            stopPlaybackService(activity);
            if (mediaSession != null) {
                mediaSession.setActive(false);
                mediaSession.release();
                mediaSession = null;
            }
            return;
        }
        MediaMetadata.Builder builder=new MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE,title)
            .putString(MediaMetadata.METADATA_KEY_ARTIST,artist)
            .putString(MediaMetadata.METADATA_KEY_ALBUM,album)
            .putLong(MediaMetadata.METADATA_KEY_DURATION,duration);
        Bitmap art=decodeArt(data.optString("art"));
        if(art!=null)builder.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART,art);
        mediaSession.setMetadata(builder.build());
        long actions=PlaybackState.ACTION_PLAY|PlaybackState.ACTION_PAUSE|PlaybackState.ACTION_PLAY_PAUSE
            |PlaybackState.ACTION_SKIP_TO_NEXT|PlaybackState.ACTION_SKIP_TO_PREVIOUS|PlaybackState.ACTION_SEEK_TO;
        mediaSession.setPlaybackState(new PlaybackState.Builder().setActions(actions)
            .setState(playing?PlaybackState.STATE_PLAYING:(active?PlaybackState.STATE_PAUSED:PlaybackState.STATE_STOPPED),position,1f)
            .build());
        mediaSession.setActive(active);
        setSessionActivity(activity,data.optString("action"));
        syncPlaybackService(activity, title, artist, album, duration, position, playing, active);
    }
    private static void syncPlaybackService(Activity activity, String title, String artist,
            String album, long duration, long position, boolean playing, boolean active) {
        if (!active) {
            stopPlaybackService(activity);
            return;
        }
        try {
            Intent update = new Intent(activity, VeyPlaybackService.class)
                .setAction(VeyPlaybackService.ACTION_UPDATE)
                .putExtra(VeyPlaybackService.EXTRA_TITLE, title)
                .putExtra(VeyPlaybackService.EXTRA_ARTIST, artist)
                .putExtra(VeyPlaybackService.EXTRA_ALBUM, album)
                .putExtra(VeyPlaybackService.EXTRA_DURATION, duration)
                .putExtra(VeyPlaybackService.EXTRA_POSITION, position)
                .putExtra(VeyPlaybackService.EXTRA_PLAYING, playing)
                .putExtra(VeyPlaybackService.EXTRA_SESSION_TOKEN, mediaSession.getSessionToken());
            if (android.os.Build.VERSION.SDK_INT >= 26 && !playbackServiceStarted) {
                activity.startForegroundService(update);
            } else {
                activity.startService(update);
            }
            playbackServiceStarted = true;
        } catch (RuntimeException error) {
            playbackServiceStarted = false;
            android.util.Log.e("VeyBridge", "Could not start Android playback foreground service", error);
        }
    }
    private static void stopPlaybackService(Activity activity) {
        try {
            activity.stopService(new Intent(activity, VeyPlaybackService.class));
        } catch (RuntimeException error) {
            android.util.Log.e("VeyBridge", "Could not stop Android playback foreground service", error);
        } finally {
            playbackServiceStarted = false;
        }
    }
    private static Bitmap decodeArt(String path) {
        if(path==null||path.isEmpty())return null;
        try {
            BitmapFactory.Options options=new BitmapFactory.Options();
            options.inSampleSize=2;
            return BitmapFactory.decodeFile(path,options);
        } catch(Exception e) {
            return null;
        }
    }
    private static void closeVideo() {
        prepared=false;
        if(player!=null){player.release();player=null;}
        if(surface!=null){surface.release();surface=null;}
        if(texture!=null){if(texture.getParent() instanceof ViewGroup)((ViewGroup)texture.getParent()).removeView(texture);texture=null;}
        videoUrl="";
    }
    private static void reportVideoFailure() {
        if (videoReportedFailure || videoState == null) return;
        videoReportedFailure = true;
        try {
            org.json.JSONObject event = new org.json.JSONObject();
            event.put("action", "video-failed");
            event.put("trackKey", videoState.optString("trackKey"));
            mediaMessages.offer(event.toString());
        } catch (org.json.JSONException ignored) {
            videoReportedFailure = false;
        }
    }
    private static void prepare(Activity activity) {
        if(texture==null||!texture.isAvailable()||videoUrl.isEmpty()||failed||player!=null||videoState==null||!videoState.optBoolean("visible")||!windowVisible)return;
        try {
            player=new MediaPlayer(); surface=new Surface(texture.getSurfaceTexture());
            player.setSurface(surface);player.setVolume(0,0);
            player.setOnPreparedListener(p->{prepared=true;sync();});
            player.setOnErrorListener((p,what,extra)->{failed=true;reportVideoFailure();prepared=false;p.release();player=null;if(surface!=null){surface.release();surface=null;}if(texture!=null)texture.setVisibility(View.INVISIBLE);return true;});
            player.setDataSource(activity,Uri.parse(videoUrl)); player.prepareAsync();
        }catch(Exception e){failed=true;reportVideoFailure();texture.setVisibility(View.INVISIBLE);}
    }
    private static void video(Activity activity,JSONObject state) throws Exception {
        videoState=state;
        String url=state.optString("url");
        if(!url.equals(videoUrl)) {
            closeVideo(); videoUrl=url;failed=false;videoReportedFailure=false;
            if(url.isEmpty()||!"https".equals(Uri.parse(url).getScheme()))return;
            texture=new TextureView(activity){
                @Override protected void onWindowVisibilityChanged(int visibility){super.onWindowVisibilityChanged(visibility);windowVisible=visibility==View.VISIBLE;if(!windowVisible&&prepared&&player!=null)try{player.pause();}catch(Exception ignored){}}
            };
            texture.setOpaque(false); texture.setFocusable(false);texture.setClickable(false);
            texture.setSurfaceTextureListener(new TextureView.SurfaceTextureListener(){
                public void onSurfaceTextureAvailable(SurfaceTexture t,int w,int h){prepare(activity);}
                public void onSurfaceTextureSizeChanged(SurfaceTexture t,int w,int h){}
                public boolean onSurfaceTextureDestroyed(SurfaceTexture t){if(player!=null){player.release();player=null;}if(surface!=null){surface.release();surface=null;}prepared=false;return true;}
                public void onSurfaceTextureUpdated(SurfaceTexture t){}
            });
            ((ViewGroup)activity.findViewById(android.R.id.content)).addView(texture,new FrameLayout.LayoutParams(1,1));
        }
        if(texture==null)return;
        JSONObject b=state.getJSONObject("bounds");
        FrameLayout.LayoutParams params=new FrameLayout.LayoutParams(Math.max(1,b.optInt("width")),Math.max(1,b.optInt("height")));
        params.leftMargin=b.optInt("x");params.topMargin=b.optInt("y");texture.setLayoutParams(params);
        boolean visible=state.optBoolean("visible")&&!failed&&windowVisible;
        // A visible transparent TextureView must create its SurfaceTexture before prepare.
        texture.setVisibility(visible?View.VISIBLE:View.INVISIBLE);
        texture.setAlpha(prepared?1f:0f);
        if(visible&&player==null&&texture.isAvailable())prepare(activity);
        sync();
    }
    private static void sync() {
        if(!prepared||player==null||videoState==null)return;
        try {
            boolean playing=videoState.optBoolean("playing")&&videoState.optBoolean("visible")&&windowVisible;
            if(player.getDuration()>0 && videoState.optDouble("position")*1000>=player.getDuration()){
                if(player.isPlaying())player.pause();if(texture!=null)texture.setVisibility(View.INVISIBLE);return;
            }
            int target=(int)Math.max(0,Math.min(player.getDuration(),videoState.optDouble("position")*1000));
            if(Math.abs(player.getCurrentPosition()-target)>(playing?250:40))player.seekTo(target,MediaPlayer.SEEK_CLOSEST);
            float rate=(float)Math.max(0.25,Math.min(4,videoState.optDouble("rate",1)));
            try{if(playing){player.setPlaybackParams(new PlaybackParams().setSpeed(rate));if(!player.isPlaying())player.start();}
            else if(player.isPlaying())player.pause();}
            catch(IllegalStateException ignored){if(playing&&!player.isPlaying())player.start();}
            player.setVolume(0,0);
            if(texture!=null&&videoState.optBoolean("visible")&&windowVisible){
                int vw=player.getVideoWidth(),vh=player.getVideoHeight();
                float width=texture.getWidth(),height=texture.getHeight();
                if(vw>0&&vh>0&&width>0&&height>0){
                    float scale=Math.min(width/vw,height/vh);
                    android.graphics.Matrix matrix=new android.graphics.Matrix();
                    matrix.setScale(vw*scale/width,vh*scale/height,width/2,height/2);texture.setTransform(matrix);
                }
                texture.setAlpha(1);texture.setVisibility(View.VISIBLE);
            }
        }catch(Exception e){failed=true;reportVideoFailure();if(texture!=null)texture.setVisibility(View.INVISIBLE);}
    }
}
