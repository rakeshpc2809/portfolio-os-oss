package com.portfolioos.core.sync;

import com.portfolioos.sync.v1.PortfolioSnapshot;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.stereotype.Service;

import java.io.IOException;
import java.security.GeneralSecurityException;
import java.util.concurrent.CompletableFuture;

/**
 * Orchestrates fail-closed snapshot assembly, in-memory .posync encryption,
 * and Google Drive appDataFolder publication.
 */
@Service
public class MobileSyncService {

    private static final Logger log = LoggerFactory.getLogger(MobileSyncService.class);

    private final SnapshotAssembler snapshotAssembler;
    private final DriveAppDataPublisher publisher;
    private final MobileSyncProperties properties;

    @Autowired
    public MobileSyncService(
        SnapshotAssembler snapshotAssembler,
        DriveAppDataPublisher publisher,
        MobileSyncProperties properties
    ) {
        this.snapshotAssembler = snapshotAssembler;
        this.publisher = publisher;
        this.properties = properties;
    }

    public boolean isEnabledAndConfigured() {
        return publisher != null && publisher.isConfigured();
    }

    public DriveAppDataPublisher.PublishResult publishNow() throws GeneralSecurityException, IOException {
        if (!isEnabledAndConfigured()) {
            throw new IllegalStateException("Mobile sync is disabled or missing required configuration");
        }
        PortfolioSnapshot snapshot = snapshotAssembler.assemble();
        byte[] posyncBytes = PosyncCryptoPacker.pack(snapshot, properties.getPassphrase().toCharArray());
        return publisher.publish(posyncBytes);
    }

    /**
     * Triggers an asynchronous post-commit snapshot publication.
     * Any failure is logged as a warning and never propagates to callers or rolls back local SQLite state.
     */
    public void publishAsyncIfEnabled() {
        if (!isEnabledAndConfigured()) {
            return;
        }
        CompletableFuture.runAsync(() -> {
            try {
                DriveAppDataPublisher.PublishResult res = publishNow();
                log.info("Async mobile sync published fileId={} bytes={}", res.fileId(), res.bytes());
            } catch (Exception e) {
                log.warn("Async mobile sync failed (local ledger unaffected): {}", e.getMessage());
            }
        });
    }
}
