package com.portfolioos.core.sync;

import com.google.api.client.auth.oauth2.Credential;
import com.google.api.client.extensions.java6.auth.oauth2.AuthorizationCodeInstalledApp;
import com.google.api.client.extensions.jetty.auth.oauth2.LocalServerReceiver;
import com.google.api.client.googleapis.auth.oauth2.GoogleAuthorizationCodeFlow;
import com.google.api.client.googleapis.auth.oauth2.GoogleClientSecrets;
import com.google.api.client.googleapis.javanet.GoogleNetHttpTransport;
import com.google.api.client.http.ByteArrayContent;
import com.google.api.client.http.HttpTransport;
import com.google.api.client.json.JsonFactory;
import com.google.api.client.json.gson.GsonFactory;
import com.google.api.client.util.store.FileDataStoreFactory;
import com.google.api.services.drive.Drive;
import com.google.api.services.drive.DriveScopes;
import com.google.api.services.drive.model.File;
import com.google.api.services.drive.model.FileList;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.stereotype.Service;

import java.io.IOException;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.GeneralSecurityException;
import java.util.List;
import java.util.Objects;

/**
 * Publishes encrypted {@code .posync} snapshots to Google Drive's hidden {@code appDataFolder}.
 * Scoped strictly to {@link DriveScopes#DRIVE_APPDATA} with zero plaintext disk writes.
 */
@Service
public class DriveAppDataPublisher {

    private static final Logger log = LoggerFactory.getLogger(DriveAppDataPublisher.class);
    private static final String APPLICATION_NAME = "PortfolioOS-CoreNode";
    private static final JsonFactory JSON_FACTORY = GsonFactory.getDefaultInstance();
    private static final List<String> SCOPES = List.of(DriveScopes.DRIVE_APPDATA);

    public record PublishResult(
        String fileId,
        String modifiedTime,
        String md5Checksum,
        long bytes
    ) {}

    @FunctionalInterface
    interface DriveClientSupplier {
        Drive get() throws GeneralSecurityException, IOException;
    }

    private final MobileSyncProperties properties;
    private final DriveClientSupplier driveClientSupplier;
    private volatile Drive cachedDrive;

    @Autowired
    public DriveAppDataPublisher(MobileSyncProperties properties) {
        this.properties = Objects.requireNonNull(properties, "properties must not be null");
        this.driveClientSupplier = this::buildDriveClient;
    }

    DriveAppDataPublisher(MobileSyncProperties properties, DriveClientSupplier driveClientSupplier) {
        this.properties = Objects.requireNonNull(properties, "properties must not be null");
        this.driveClientSupplier = Objects.requireNonNull(driveClientSupplier, "driveClientSupplier must not be null");
    }

    public boolean isConfigured() {
        if (!properties.isEnabled()) {
            return false;
        }
        if (properties.getPassphrase() == null || properties.getPassphrase().isBlank()) {
            return false;
        }
        if (properties.getCredentialsPath() == null || properties.getCredentialsPath().isBlank()) {
            return false;
        }
        if (properties.getTokenStorePath() == null || properties.getTokenStorePath().isBlank()) {
            return false;
        }
        return Files.isRegularFile(Path.of(properties.getCredentialsPath()));
    }

    public PublishResult publish(byte[] posyncBytes) throws GeneralSecurityException, IOException {
        if (posyncBytes == null || posyncBytes.length == 0) {
            throw new IllegalArgumentException("Encrypted POSYNC payload must not be empty");
        }
        Drive drive = getOrCreateDriveClient();
        String fileName = properties.getFileName();
        String query = "name = '" + fileName.replace("'", "\\'") + "' and trashed = false";

        FileList existing = drive.files().list()
            .setSpaces("appDataFolder")
            .setQ(query)
            .setFields("files(id, name)")
            .setPageSize(1)
            .execute();

        ByteArrayContent content = new ByteArrayContent("application/octet-stream", posyncBytes);
        File resultFile;
        if (existing.getFiles() != null && !existing.getFiles().isEmpty()) {
            String existingId = existing.getFiles().get(0).getId();
            File metadata = new File().setName(fileName);
            resultFile = drive.files().update(existingId, metadata, content)
                .setFields("id, modifiedTime, md5Checksum, size")
                .execute();
            log.info("Updated Google Drive appDataFolder snapshot fileId={} bytes={}", resultFile.getId(), posyncBytes.length);
        } else {
            File metadata = new File()
                .setName(fileName)
                .setParents(List.of("appDataFolder"));
            resultFile = drive.files().create(metadata, content)
                .setFields("id, modifiedTime, md5Checksum, size")
                .execute();
            log.info("Created Google Drive appDataFolder snapshot fileId={} bytes={}", resultFile.getId(), posyncBytes.length);
        }

        long size = resultFile.getSize() != null ? resultFile.getSize() : posyncBytes.length;
        String modifiedTime = resultFile.getModifiedTime() != null ? resultFile.getModifiedTime().toStringRfc3339() : "";
        String md5 = resultFile.getMd5Checksum() != null ? resultFile.getMd5Checksum() : "";
        return new PublishResult(resultFile.getId(), modifiedTime, md5, size);
    }

    private Drive getOrCreateDriveClient() throws GeneralSecurityException, IOException {
        Drive current = cachedDrive;
        if (current != null) {
            return current;
        }
        synchronized (this) {
            if (cachedDrive == null) {
                cachedDrive = driveClientSupplier.get();
            }
            return cachedDrive;
        }
    }

    private Drive buildDriveClient() throws GeneralSecurityException, IOException {
        if (!isConfigured()) {
            throw new IllegalStateException("Google Drive mobile sync is not configured or disabled");
        }
        HttpTransport httpTransport = GoogleNetHttpTransport.newTrustedTransport();
        Credential credential = authorize(httpTransport, properties.getCredentialsPath(), properties.getTokenStorePath());
        return new Drive.Builder(httpTransport, JSON_FACTORY, credential)
            .setApplicationName(APPLICATION_NAME)
            .build();
    }

    public static Credential authorize(HttpTransport httpTransport, String credentialsPath, String tokenStorePath)
        throws IOException {
        Path credFile = Path.of(credentialsPath);
        if (!Files.isRegularFile(credFile)) {
            throw new IOException("Google OAuth client credentials file not found: " + credentialsPath);
        }
        Path tokenDir = Path.of(tokenStorePath);
        Files.createDirectories(tokenDir);

        try (InputStreamReader reader = new InputStreamReader(Files.newInputStream(credFile), StandardCharsets.UTF_8)) {
            GoogleClientSecrets clientSecrets = GoogleClientSecrets.load(JSON_FACTORY, reader);
            GoogleAuthorizationCodeFlow flow = new GoogleAuthorizationCodeFlow.Builder(
                httpTransport, JSON_FACTORY, clientSecrets, SCOPES
            )
                .setDataStoreFactory(new FileDataStoreFactory(tokenDir.toFile()))
                .setAccessType("offline")
                .build();

            LocalServerReceiver receiver = new LocalServerReceiver.Builder().setPort(8888).build();
            return new AuthorizationCodeInstalledApp(flow, receiver).authorize("user");
        }
    }

    /**
     * One-time OAuth2 installed-app authorization CLI helper for CachyOS.
     * Usage: java ... com.portfolioos.core.sync.DriveAppDataPublisher <credentials.json> <token-dir>
     */
    public static void main(String[] args) throws Exception {
        String credPath = args.length > 0 ? args[0] : System.getenv("POSYNC_GDRIVE_CREDENTIALS_PATH");
        String tokenDir = args.length > 1 ? args[1] : System.getenv("POSYNC_GDRIVE_TOKEN_DIR");
        if (credPath == null || credPath.isBlank() || tokenDir == null || tokenDir.isBlank()) {
            System.err.println("Usage: DriveAppDataPublisher <credentials.json> <token-dir>");
            System.err.println("Or set POSYNC_GDRIVE_CREDENTIALS_PATH and POSYNC_GDRIVE_TOKEN_DIR.");
            System.exit(1);
        }
        HttpTransport httpTransport = GoogleNetHttpTransport.newTrustedTransport();
        authorize(httpTransport, credPath, tokenDir);
        System.out.println("Google Drive appDataFolder OAuth2 authorization succeeded. Token stored in: " + tokenDir);
    }
}
