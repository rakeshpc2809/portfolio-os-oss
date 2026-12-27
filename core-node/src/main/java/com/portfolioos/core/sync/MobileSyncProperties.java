package com.portfolioos.core.sync;

import org.springframework.boot.context.properties.ConfigurationProperties;

@ConfigurationProperties(prefix = "portfolio.mobile-sync")
public class MobileSyncProperties {

    private boolean enabled = false;
    private String passphrase = "";
    private String credentialsPath = "";
    private String tokenStorePath = "";
    private String fileName = "portfolio_latest.posync";

    public boolean isEnabled() {
        return enabled;
    }

    public void setEnabled(boolean enabled) {
        this.enabled = enabled;
    }

    public String getPassphrase() {
        return passphrase;
    }

    public void setPassphrase(String passphrase) {
        this.passphrase = passphrase;
    }

    public String getCredentialsPath() {
        return credentialsPath;
    }

    public void setCredentialsPath(String credentialsPath) {
        this.credentialsPath = credentialsPath;
    }

    public String getTokenStorePath() {
        return tokenStorePath;
    }

    public void setTokenStorePath(String tokenStorePath) {
        this.tokenStorePath = tokenStorePath;
    }

    public String getFileName() {
        return fileName;
    }

    public void setFileName(String fileName) {
        this.fileName = (fileName != null && !fileName.isBlank()) ? fileName : "portfolio_latest.posync";
    }
}
