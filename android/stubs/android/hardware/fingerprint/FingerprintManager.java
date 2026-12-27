package android.hardware.fingerprint;

public class FingerprintManager {
  public abstract static class AuthenticationCallback {
    public void onAuthenticationSucceeded(AuthenticationResult result) {}

    public void onAuthenticationError(int code, CharSequence message) {}
  }

  public static class AuthenticationResult {}
}
