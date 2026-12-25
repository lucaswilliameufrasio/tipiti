// JNI bridge for com.margelo.nitro.app.tipiti.EngineJni. Kotlin owns the
// threads; each call here blocks the calling (background) thread.
#include <android/log.h>
#include <jni.h>

#include <string>

#include "tipiti_engine.h"

namespace {

struct Listener {
    JNIEnv *  env;
    jobject   obj;
    jmethodID on_progress;
    jmethodID should_abort;
};

void progress(void * user, int64_t done_ms, int64_t total_ms, int blocks_done, int blocks_total) {
    auto * l = static_cast<Listener *>(user);
    l->env->CallVoidMethod(l->obj, l->on_progress, static_cast<jlong>(done_ms), static_cast<jlong>(total_ms),
                           static_cast<jint>(blocks_done), static_cast<jint>(blocks_total));
    if (l->env->ExceptionCheck()) {
        l->env->ExceptionClear();
    }
}

int should_abort(void * user) {
    auto *         l = static_cast<Listener *>(user);
    const jboolean r = l->env->CallBooleanMethod(l->obj, l->should_abort);
    if (l->env->ExceptionCheck()) {
        l->env->ExceptionClear();
        return 1;
    }
    return r ? 1 : 0;
}

void throw_runtime(JNIEnv * env, const std::string & msg) {
    jclass cls = env->FindClass("java/lang/RuntimeException");
    env->ThrowNew(cls, msg.c_str());
}

std::string to_string(JNIEnv * env, jstring s) {
    if (s == nullptr) {
        return {};
    }
    const char * c = env->GetStringUTFChars(s, nullptr);
    std::string  out(c);
    env->ReleaseStringUTFChars(s, c);
    return out;
}

}  // namespace

extern "C" {

JNIEXPORT jlong JNICALL Java_com_margelo_nitro_app_tipiti_EngineJni_nativeOpen(JNIEnv * env, jclass, jstring model,
                                                                                jint threads) {
    char        err[512] = { 0 };
    tp_engine * engine   = nullptr;
    if (tp_engine_open(to_string(env, model).c_str(), threads, &engine, err, sizeof err) != TP_OK) {
        throw_runtime(env, err);
        return 0;
    }
    return reinterpret_cast<jlong>(engine);
}

JNIEXPORT void JNICALL Java_com_margelo_nitro_app_tipiti_EngineJni_nativeClose(JNIEnv *, jclass, jlong handle) {
    tp_engine_close(reinterpret_cast<tp_engine *>(handle));
}

// Returns 0 when done, 1 when aborted; throws on error.
JNIEXPORT jint JNICALL Java_com_margelo_nitro_app_tipiti_EngineJni_nativeTranscribe(JNIEnv * env, jclass, jlong handle,
                                                                                     jstring dir, jstring language,
                                                                                     jobject listener) {
    jclass   cls = env->GetObjectClass(listener);
    Listener l{ env, listener, env->GetMethodID(cls, "onProgress", "(JJII)V"),
                env->GetMethodID(cls, "shouldAbort", "()Z") };
    if (l.on_progress == nullptr || l.should_abort == nullptr) {
        return -1;  // NoSuchMethodError is already pending
    }
    const std::string lang = to_string(env, language);
    tp_run_options    opts;
    tp_run_options_init(&opts);
    opts.language     = lang.empty() ? "pt" : lang.c_str();
    opts.on_progress  = progress;
    opts.should_abort = should_abort;
    opts.user_data    = &l;
    char            err[512] = { 0 };
    const tp_status st       = tp_engine_transcribe(reinterpret_cast<tp_engine *>(handle), to_string(env, dir).c_str(),
                                                    &opts, err, sizeof err);
    if (st == TP_OK) {
        return 0;
    }
    if (st == TP_ABORTED) {
        return 1;
    }
    __android_log_print(ANDROID_LOG_WARN, "tipiti", "transcribe failed: %s", err);
    throw_runtime(env, err);
    return -1;
}

JNIEXPORT jstring JNICALL Java_com_margelo_nitro_app_tipiti_EngineJni_nativeVersion(JNIEnv * env, jclass) {
    return env->NewStringUTF(tp_engine_version());
}

}  // extern "C"
