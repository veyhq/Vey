package su.vey.app.data

import android.Manifest
import android.content.ContentUris
import android.content.Context
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import androidx.core.content.ContextCompat
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

object LocalAudioScanner {

    fun requiredAudioPermission(): String =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            Manifest.permission.READ_MEDIA_AUDIO
        } else {
            Manifest.permission.READ_EXTERNAL_STORAGE
        }

    fun hasAudioPermission(context: Context): Boolean =
        ContextCompat.checkSelfPermission(context, requiredAudioPermission()) ==
            PackageManager.PERMISSION_GRANTED

    fun hasNotificationPermission(context: Context): Boolean =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) ==
                PackageManager.PERMISSION_GRANTED
        } else {
            true
        }

    suspend fun scanDeviceAudio(context: Context): List<Track> = withContext(Dispatchers.IO) {
        if (!hasAudioPermission(context)) return@withContext emptyList()

        val resolver = context.contentResolver
        val collection = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL)
        } else {
            MediaStore.Audio.Media.EXTERNAL_CONTENT_URI
        }

        val projection = arrayOf(
            MediaStore.Audio.Media._ID,
            MediaStore.Audio.Media.TITLE,
            MediaStore.Audio.Media.ARTIST,
            MediaStore.Audio.Media.ALBUM,
            MediaStore.Audio.Media.ALBUM_ID,
            MediaStore.Audio.Media.DURATION,
            MediaStore.Audio.Media.IS_MUSIC,
        )

        val selection = "${MediaStore.Audio.Media.IS_MUSIC} != 0 AND ${MediaStore.Audio.Media.DURATION} >= ?"
        val selectionArgs = arrayOf("5000")
        val sortOrder = "${MediaStore.Audio.Media.DATE_ADDED} DESC"
        val albumArtBase = Uri.parse("content://media/external/audio/albumart")

        val results = ArrayList<Track>()
        try {
            resolver.query(collection, projection, selection, selectionArgs, sortOrder)?.use { cursor ->
                val idCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media._ID)
                val titleCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.TITLE)
                val artistCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.ARTIST)
                val albumCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.ALBUM)
                val albumIdCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.ALBUM_ID)
                val durationCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.DURATION)

                while (cursor.moveToNext()) {
                    val id = cursor.getLong(idCol)
                    val title = cursor.getString(titleCol).orEmpty().trim().ifBlank { "Без назви" }
                    val rawArtist = cursor.getString(artistCol).orEmpty().trim()
                    val artist = if (rawArtist.equals("<unknown>", ignoreCase = true) || rawArtist.isBlank()) {
                        "Невідомий виконавець"
                    } else {
                        rawArtist
                    }
                    val rawAlbum = cursor.getString(albumCol).orEmpty().trim()
                    val album = if (rawAlbum.equals("<unknown>", ignoreCase = true)) "" else rawAlbum
                    val albumId = cursor.getLong(albumIdCol)
                    val durationMs = cursor.getLong(durationCol).coerceAtLeast(0L)

                    val contentUri = ContentUris.withAppendedId(
                        MediaStore.Audio.Media.EXTERNAL_CONTENT_URI,
                        id,
                    )
                    val artUri = if (albumId > 0L) {
                        ContentUris.withAppendedId(albumArtBase, albumId).toString()
                    } else {
                        ""
                    }

                    results.add(
                        Track(
                            videoId = "local:$id",
                            title = title,
                            artist = artist,
                            album = album,
                            thumbnailUrl = artUri,
                            durationSecs = durationMs / 1000.0,
                            kind = "song",
                            localUri = contentUri.toString(),
                            isLocal = true,
                        ),
                    )
                }
            }
        } catch (_: SecurityException) {
            return@withContext emptyList()
        } catch (_: Exception) {
            return@withContext emptyList()
        }
        results
    }

    fun groupAlbums(tracks: List<Track>): List<LocalCollection> =
        tracks
            .filter { it.album.isNotBlank() }
            .groupBy { "${it.album.lowercase()}::${it.artist.lowercase()}" }
            .entries
            .map { (key, list) ->
                val first = list.first()
                LocalCollection(
                    kind = "album",
                    key = key,
                    title = first.album,
                    subtitle = first.artist.ifBlank { "Невідомий виконавець" },
                    artworkUrl = list.firstOrNull { it.thumbnailUrl.isNotBlank() }?.thumbnailUrl,
                    tracks = list,
                )
            }
            .sortedBy { it.title.lowercase() }

    fun groupArtists(tracks: List<Track>): List<LocalCollection> =
        tracks
            .filter { it.artist.isNotBlank() }
            .groupBy { it.artist.lowercase() }
            .entries
            .map { (key, list) ->
                val first = list.first()
                LocalCollection(
                    kind = "artist",
                    key = key,
                    title = first.artist,
                    subtitle = "${list.size} треків",
                    artworkUrl = list.firstOrNull { it.thumbnailUrl.isNotBlank() }?.thumbnailUrl,
                    tracks = list,
                )
            }
            .sortedBy { it.title.lowercase() }
}
