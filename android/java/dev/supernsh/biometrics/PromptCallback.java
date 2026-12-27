package dev.supernsh.biometrics;

import android.content.DialogInterface;
import android.hardware.biometrics.BiometricPrompt;
import java.util.concurrent.LinkedBlockingQueue;

public final class PromptCallback extends BiometricPrompt.AuthenticationCallback
    implements DialogInterface.OnClickListener {
  private final LinkedBlockingQueue<Integer> answers;

  public PromptCallback(LinkedBlockingQueue<Integer> answers) {
    this.answers = answers;
  }

  @Override
  public void onAuthenticationSucceeded(BiometricPrompt.AuthenticationResult result) {
    answers.offer(0);
  }

  @Override
  public void onAuthenticationError(int code, CharSequence message) {
    answers.offer(code);
  }

  @Override
  public void onClick(DialogInterface dialog, int which) {
    answers.offer(-2);
  }
}
