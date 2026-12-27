package dev.supernsh.biometrics;

import android.content.Context;
import android.hardware.fingerprint.FingerprintManager;
import android.os.Handler;
import android.os.Looper;
import android.widget.Toast;
import java.util.concurrent.LinkedBlockingQueue;

@SuppressWarnings("deprecation")
public final class FingerprintCallback extends FingerprintManager.AuthenticationCallback {
  private final LinkedBlockingQueue<Integer> answers;

  public FingerprintCallback(LinkedBlockingQueue<Integer> answers) {
    this.answers = answers;
  }

  public static void say(final Context context, final CharSequence text) {
    new Handler(Looper.getMainLooper())
        .post(
            new Runnable() {
              @Override
              public void run() {
                Toast.makeText(context, text, Toast.LENGTH_LONG).show();
              }
            });
  }

  @Override
  public void onAuthenticationSucceeded(FingerprintManager.AuthenticationResult result) {
    answers.offer(0);
  }

  @Override
  public void onAuthenticationError(int code, CharSequence message) {
    answers.offer(code);
  }
}
