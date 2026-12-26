#include <jni.h>
#include <android/log.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "vey_fw.h"
#include "vey_fw_fs.h"
#include "yt_ffi.h"

#define LOG_TAG "VeyFastTube"
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, LOG_TAG, __VA_ARGS__)
#define LOGD(...) __android_log_print(ANDROID_LOG_DEBUG, LOG_TAG, __VA_ARGS__)

static JavaVM *g_jvm = NULL;
static jobject g_transport_obj = NULL;
static jmethodID g_transport_mid = NULL;
static jclass g_string_cls = NULL;

JNIEXPORT jint JNICALL JNI_OnLoad(JavaVM *vm, void *reserved) {
    (void)reserved;
    g_jvm = vm;
    return JNI_VERSION_1_6;
}

static JNIEnv *acquire_env(bool *out_attached) {
    *out_attached = false;
    if (!g_jvm) return NULL;
    JNIEnv *env = NULL;
    jint rc = (*g_jvm)->GetEnv(g_jvm, (void **)&env, JNI_VERSION_1_6);
    if (rc == JNI_EDETACHED) {
        if ((*g_jvm)->AttachCurrentThread(g_jvm, &env, NULL) == JNI_OK) {
            *out_attached = true;
            return env;
        }
        return NULL;
    }
    return rc == JNI_OK ? env : NULL;
}

static void release_env(bool attached) {
    if (attached && g_jvm) {
        (*g_jvm)->DetachCurrentThread(g_jvm);
    }
}

static fw_status jni_http_transport(
    void *transport_user,
    const fw_http_request *req,
    fw_http_response *resp,
    fw_http_chunk_fn stream_cb,
    void *stream_user
) {
    (void)transport_user;
    if (!req || !req->url || !resp) return FW_ERR_INVALID;
    if (!g_transport_obj || !g_transport_mid || !g_string_cls) {
        snprintf(resp->error, sizeof(resp->error), "HTTP transport not initialized");
        return FW_ERR_UNSUPPORTED;
    }

    bool attached = false;
    JNIEnv *env = acquire_env(&attached);
    if (!env) {
        snprintf(resp->error, sizeof(resp->error), "Failed to attach JNIEnv");
        return FW_ERR_NET;
    }

    fw_status result_status = FW_ERR_NET;
    jstring jMethod = (*env)->NewStringUTF(env, req->method ? req->method : "GET");
    jstring jUrl = (*env)->NewStringUTF(env, req->url);

    jsize hcount = (jsize)req->header_count;
    jobjectArray jHeaderNames = (*env)->NewObjectArray(env, hcount, g_string_cls, NULL);
    jobjectArray jHeaderVals = (*env)->NewObjectArray(env, hcount, g_string_cls, NULL);
    for (jsize i = 0; i < hcount; i++) {
        jstring k = (*env)->NewStringUTF(env, req->headers[i].name ? req->headers[i].name : "");
        jstring v = (*env)->NewStringUTF(env, req->headers[i].value ? req->headers[i].value : "");
        (*env)->SetObjectArrayElement(env, jHeaderNames, i, k);
        (*env)->SetObjectArrayElement(env, jHeaderVals, i, v);
        (*env)->DeleteLocalRef(env, k);
        (*env)->DeleteLocalRef(env, v);
    }

    jbyteArray jReqBody = NULL;
    if (req->body && req->body_len > 0) {
        jReqBody = (*env)->NewByteArray(env, (jsize)req->body_len);
        if (jReqBody) {
            (*env)->SetByteArrayRegion(env, jReqBody, 0, (jsize)req->body_len, (const jbyte *)req->body);
        }
    }

    jintArray jOutMeta = (*env)->NewIntArray(env, 2);
    jobjectArray jOutStr = (*env)->NewObjectArray(env, 2, g_string_cls, NULL);
    jint timeoutMs = (jint)(req->timeout_ms ? req->timeout_ms : 25000);

    jbyteArray jRespBytes = (jbyteArray)(*env)->CallObjectMethod(
        env, g_transport_obj, g_transport_mid,
        jMethod, jUrl, jHeaderNames, jHeaderVals, jReqBody, timeoutMs, jOutMeta, jOutStr
    );

    if ((*env)->ExceptionCheck(env)) {
        (*env)->ExceptionClear(env);
        snprintf(resp->error, sizeof(resp->error), "JNI HTTP exception");
        result_status = FW_ERR_NET;
        goto cleanup;
    }

    jint meta[2] = { 0, 0 };
    (*env)->GetIntArrayRegion(env, jOutMeta, 0, 2, meta);
    resp->http_code = (int)meta[0];
    int net_status = (int)meta[1];

    jstring jCt = (jstring)(*env)->GetObjectArrayElement(env, jOutStr, 0);
    if (jCt) {
        const char *ct = (*env)->GetStringUTFChars(env, jCt, NULL);
        if (ct && ct[0]) resp->content_type = fw_strdup(ct);
        if (ct) (*env)->ReleaseStringUTFChars(env, jCt, ct);
        (*env)->DeleteLocalRef(env, jCt);
    }
    jstring jErr = (jstring)(*env)->GetObjectArrayElement(env, jOutStr, 1);
    if (jErr) {
        const char *er = (*env)->GetStringUTFChars(env, jErr, NULL);
        if (er && er[0]) snprintf(resp->error, sizeof(resp->error), "%s", er);
        if (er) (*env)->ReleaseStringUTFChars(env, jErr, er);
        (*env)->DeleteLocalRef(env, jErr);
    }

    if (net_status != 0) {
        result_status = (fw_status)net_status;
        resp->status = result_status;
        goto cleanup;
    }

    if (jRespBytes) {
        jsize blen = (*env)->GetArrayLength(env, jRespBytes);
        if (req->max_body > 0 && (size_t)blen > req->max_body) {
            result_status = FW_ERR_TOO_LARGE;
            snprintf(resp->error, sizeof(resp->error), "response exceeds max_body");
            goto cleanup;
        }
        jbyte *bptr = (*env)->GetByteArrayElements(env, jRespBytes, NULL);
        if (bptr) {
            if (stream_cb) {
                bool cont = stream_cb(bptr, (size_t)blen, stream_user);
                result_status = cont ? FW_OK : FW_ERR_CANCELLED;
            } else if (fw_buf_append(&resp->body, bptr, (size_t)blen)) {
                result_status = FW_OK;
            } else {
                result_status = FW_ERR_OOM;
            }
            (*env)->ReleaseByteArrayElements(env, jRespBytes, bptr, JNI_ABORT);
        }
    } else {
        result_status = FW_OK;
    }
    resp->status = result_status;

cleanup:
    if (jRespBytes) (*env)->DeleteLocalRef(env, jRespBytes);
    if (jOutStr) (*env)->DeleteLocalRef(env, jOutStr);
    if (jOutMeta) (*env)->DeleteLocalRef(env, jOutMeta);
    if (jReqBody) (*env)->DeleteLocalRef(env, jReqBody);
    if (jHeaderNames) (*env)->DeleteLocalRef(env, jHeaderNames);
    if (jHeaderVals) (*env)->DeleteLocalRef(env, jHeaderVals);
    if (jUrl) (*env)->DeleteLocalRef(env, jUrl);
    if (jMethod) (*env)->DeleteLocalRef(env, jMethod);
    release_env(attached);
    return result_status;
}

typedef struct prefix_ctx {
    const char *stream_ogg_path;
    bool        emitted;
} prefix_ctx;

static bool write_file_atomic(const char *path, const void *data, size_t len) {
    if (!path || !data || len == 0) return false;
    size_t plen = strlen(path);
    char *tmp = (char *)malloc(plen + 16);
    if (!tmp) return false;
    snprintf(tmp, plen + 16, "%s.part", path);
    bool ok = fw_fs_write_file(tmp, data, len);
    if (ok) {
        if (rename(tmp, path) != 0) {
            remove(tmp);
            ok = false;
        }
    } else {
        remove(tmp);
    }
    free(tmp);
    return ok;
}

static void on_sabr_prefix(const void *prefix, size_t len, void *user) {
    prefix_ctx *ctx = (prefix_ctx *)user;
    if (!ctx || ctx->emitted || !ctx->stream_ogg_path || !prefix || len < 512) return;
    yt_remux_result remux;
    char err[128] = { 0 };
    if (yt_remux_webm_to_ogg(prefix, len, &remux, err, sizeof(err)) == FW_OK) {
        if (remux.ogg.data && remux.ogg.len >= 512) {
            if (write_file_atomic(ctx->stream_ogg_path, remux.ogg.data, remux.ogg.len)) {
                ctx->emitted = true;
            }
        }
        yt_remux_result_free(&remux);
    }
}

JNIEXPORT jint JNICALL
Java_su_vey_app_data_FastTubeNative_nativeInit(
    JNIEnv *env,
    jobject thiz,
    jstring jSolverLibJs,
    jobject jTransport
) {
    (void)thiz;
    if (!jSolverLibJs || !jTransport) return (jint)FW_ERR_INVALID;

    if (!g_string_cls) {
        jclass localStr = (*env)->FindClass(env, "java/lang/String");
        if (!localStr) return (jint)FW_ERR_INVALID;
        g_string_cls = (jclass)(*env)->NewGlobalRef(env, localStr);
        (*env)->DeleteLocalRef(env, localStr);
    }

    if (g_transport_obj) {
        (*env)->DeleteGlobalRef(env, g_transport_obj);
        g_transport_obj = NULL;
    }
    g_transport_obj = (*env)->NewGlobalRef(env, jTransport);
    jclass tCls = (*env)->GetObjectClass(env, g_transport_obj);
    g_transport_mid = (*env)->GetMethodID(
        env, tCls, "execute",
        "(Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;[Ljava/lang/String;[BI[I[Ljava/lang/String;)[B"
    );
    (*env)->DeleteLocalRef(env, tCls);
    if (!g_transport_mid) {
        LOGE("Failed to resolve HttpTransport.execute");
        return (jint)FW_ERR_INVALID;
    }

    const char *solver_js = (*env)->GetStringUTFChars(env, jSolverLibJs, NULL);
    fw_status st = yt_ffi_init_with_transport(solver_js, jni_http_transport, NULL);
    if (solver_js) (*env)->ReleaseStringUTFChars(env, jSolverLibJs, solver_js);
    LOGD("nativeInit status=%d", (int)st);
    return (jint)st;
}

JNIEXPORT void JNICALL
Java_su_vey_app_data_FastTubeNative_nativePrewarm(JNIEnv *env, jobject thiz) {
    (void)env;
    (void)thiz;
    yt_ffi_prewarm_async();
}

JNIEXPORT jboolean JNICALL
Java_su_vey_app_data_FastTubeNative_nativeIsReady(JNIEnv *env, jobject thiz) {
    (void)env;
    (void)thiz;
    return yt_ffi_fast_path_ready() ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT jstring JNICALL
Java_su_vey_app_data_FastTubeNative_nativeExtractAudioOgg(
    JNIEnv *env,
    jobject thiz,
    jstring jVideoId,
    jstring jCookie,
    jstring jVisitor,
    jstring jPlayerToken,
    jstring jStreamingToken,
    jstring jOutOggPath,
    jstring jPrefixOggPath
) {
    (void)thiz;
    if (!jVideoId || !jOutOggPath) return (*env)->NewStringUTF(env, "ERR:invalid arguments");

    const char *video_id = (*env)->GetStringUTFChars(env, jVideoId, NULL);
    const char *cookie = jCookie ? (*env)->GetStringUTFChars(env, jCookie, NULL) : NULL;
    const char *visitor = jVisitor ? (*env)->GetStringUTFChars(env, jVisitor, NULL) : NULL;
    const char *player_tok = jPlayerToken ? (*env)->GetStringUTFChars(env, jPlayerToken, NULL) : NULL;
    const char *stream_tok = jStreamingToken ? (*env)->GetStringUTFChars(env, jStreamingToken, NULL) : NULL;
    const char *out_path = (*env)->GetStringUTFChars(env, jOutOggPath, NULL);
    const char *prefix_path = jPrefixOggPath ? (*env)->GetStringUTFChars(env, jPrefixOggPath, NULL) : NULL;

    prefix_ctx pctx = { prefix_path, false };
    uint8_t *webm = NULL;
    size_t webm_len = 0;
    uint64_t duration_secs = 0;
    char *title = NULL;
    char *artist = NULL;
    char err[512] = { 0 };

    fw_status st = yt_ffi_extract_audio_with_tokens(
        video_id, (cookie && cookie[0]) ? cookie : NULL, visitor, player_tok, stream_tok,
        prefix_path ? on_sabr_prefix : NULL, &pctx,
        &webm, &webm_len, &duration_secs, &title, &artist, err, sizeof(err)
    );
    LOGD("SABR extract status=%d detail=%s bytes=%zu", (int)st,
         err[0] ? err : "<none>", webm_len);

    char result_buf[640];
    if (st == FW_OK && webm && webm_len > 0) {
        yt_remux_result remux;
        memset(&remux, 0, sizeof(remux));
        if (yt_remux_webm_to_ogg(webm, webm_len, &remux, err, sizeof(err)) == FW_OK &&
            remux.ogg.data && remux.ogg.len >= 512) {
            if (write_file_atomic(out_path, remux.ogg.data, remux.ogg.len)) {
                snprintf(result_buf, sizeof(result_buf), "OK:%llu", (unsigned long long)duration_secs);
            } else {
                snprintf(result_buf, sizeof(result_buf), "ERR:failed to write ogg file");
            }
            yt_remux_result_free(&remux);
        } else {
            snprintf(result_buf, sizeof(result_buf), "ERR:%s", err[0] ? err : "remux failed");
        }
    } else {
        snprintf(result_buf, sizeof(result_buf), "ERR:%s", err[0] ? err : fw_status_str(st));
    }

    yt_ffi_bytes_free(webm);
    yt_ffi_string_free(title);
    yt_ffi_string_free(artist);

    if (prefix_path) (*env)->ReleaseStringUTFChars(env, jPrefixOggPath, prefix_path);
    (*env)->ReleaseStringUTFChars(env, jOutOggPath, out_path);
    if (stream_tok) (*env)->ReleaseStringUTFChars(env, jStreamingToken, stream_tok);
    if (player_tok) (*env)->ReleaseStringUTFChars(env, jPlayerToken, player_tok);
    if (visitor) (*env)->ReleaseStringUTFChars(env, jVisitor, visitor);
    if (cookie) (*env)->ReleaseStringUTFChars(env, jCookie, cookie);
    (*env)->ReleaseStringUTFChars(env, jVideoId, video_id);

    return (*env)->NewStringUTF(env, result_buf);
}

JNIEXPORT jstring JNICALL
Java_su_vey_app_data_FastTubeNative_nativeSolveCipher(
    JNIEnv *env,
    jobject thiz,
    jstring jVideoId,
    jstring jSig,
    jstring jN
) {
    (void)thiz;
    if (!jVideoId) return NULL;
    const char *video_id = (*env)->GetStringUTFChars(env, jVideoId, NULL);
    const char *sig = jSig ? (*env)->GetStringUTFChars(env, jSig, NULL) : NULL;
    const char *n = jN ? (*env)->GetStringUTFChars(env, jN, NULL) : NULL;

    char *out_sig = NULL, *out_n = NULL;
    char err[256] = { 0 };
    fw_status st = yt_ffi_solve_cipher(video_id, NULL, sig, n, &out_sig, &out_n, err, sizeof(err));

    jstring result = NULL;
    if (st == FW_OK) {
        size_t len = (out_sig ? strlen(out_sig) : 0) + (out_n ? strlen(out_n) : 0) + 2;
        char *joined = (char *)malloc(len);
        if (joined) {
            snprintf(joined, len, "%s|%s", out_sig ? out_sig : "", out_n ? out_n : "");
            result = (*env)->NewStringUTF(env, joined);
            free(joined);
        }
    } else {
        LOGD("solveCipher status=%d detail=%s", (int)st, err[0] ? err : "<none>");
    }
    yt_ffi_string_free(out_sig);
    yt_ffi_string_free(out_n);

    if (n) (*env)->ReleaseStringUTFChars(env, jN, n);
    if (sig) (*env)->ReleaseStringUTFChars(env, jSig, sig);
    (*env)->ReleaseStringUTFChars(env, jVideoId, video_id);
    return result;
}
