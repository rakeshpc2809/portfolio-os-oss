package com.portfolioos.core.sync;

import com.google.api.client.http.AbstractInputStreamContent;
import com.google.api.client.util.DateTime;
import com.google.api.services.drive.Drive;
import com.google.api.services.drive.model.File;
import com.google.api.services.drive.model.FileList;
import org.junit.jupiter.api.Test;

import java.io.IOException;
import java.util.List;

import static org.junit.jupiter.api.Assertions.*;
import static org.mockito.ArgumentMatchers.*;
import static org.mockito.Mockito.*;

class DriveAppDataPublisherTest {

    private static MobileSyncProperties enabledProps() {
        MobileSyncProperties props = new MobileSyncProperties();
        props.setEnabled(true);
        props.setPassphrase("test-passphrase");
        props.setFileName("portfolio_latest.posync");
        return props;
    }

    @Test
    void createsFileInAppDataFolderWhenAbsent() throws Exception {
        Drive drive = mock(Drive.class);
        Drive.Files files = mock(Drive.Files.class);
        Drive.Files.List listReq = mock(Drive.Files.List.class);
        Drive.Files.Create createReq = mock(Drive.Files.Create.class);

        when(drive.files()).thenReturn(files);
        when(files.list()).thenReturn(listReq);
        when(listReq.setSpaces("appDataFolder")).thenReturn(listReq);
        when(listReq.setQ(anyString())).thenReturn(listReq);
        when(listReq.setFields(anyString())).thenReturn(listReq);
        when(listReq.setPageSize(1)).thenReturn(listReq);
        when(listReq.execute()).thenReturn(new FileList().setFiles(List.of()));

        File created = new File()
            .setId("new-file-id")
            .setModifiedTime(new DateTime("2026-12-07T18:00:00Z"))
            .setMd5Checksum("deadbeef")
            .setSize(42L);
        when(files.create(any(File.class), any(AbstractInputStreamContent.class))).thenReturn(createReq);
        when(createReq.setFields(anyString())).thenReturn(createReq);
        when(createReq.execute()).thenReturn(created);

        DriveAppDataPublisher publisher = new DriveAppDataPublisher(enabledProps(), () -> drive);
        DriveAppDataPublisher.PublishResult result = publisher.publish(new byte[]{1, 2, 3, 4});

        assertEquals("new-file-id", result.fileId());
        assertEquals("deadbeef", result.md5Checksum());
        assertEquals(42L, result.bytes());
        verify(files).create(argThat(f ->
            "portfolio_latest.posync".equals(f.getName()) &&
            List.of("appDataFolder").equals(f.getParents())
        ), any(AbstractInputStreamContent.class));
        verify(files, never()).update(anyString(), any(File.class), any(AbstractInputStreamContent.class));
    }

    @Test
    void updatesExistingFileInPlaceWhenPresent() throws Exception {
        Drive drive = mock(Drive.class);
        Drive.Files files = mock(Drive.Files.class);
        Drive.Files.List listReq = mock(Drive.Files.List.class);
        Drive.Files.Update updateReq = mock(Drive.Files.Update.class);

        when(drive.files()).thenReturn(files);
        when(files.list()).thenReturn(listReq);
        when(listReq.setSpaces("appDataFolder")).thenReturn(listReq);
        when(listReq.setQ(anyString())).thenReturn(listReq);
        when(listReq.setFields(anyString())).thenReturn(listReq);
        when(listReq.setPageSize(1)).thenReturn(listReq);
        when(listReq.execute()).thenReturn(new FileList().setFiles(List.of(new File().setId("existing-id"))));

        File updated = new File()
            .setId("existing-id")
            .setModifiedTime(new DateTime("2026-12-07T18:05:00Z"))
            .setMd5Checksum("cafebabe")
            .setSize(64L);
        when(files.update(eq("existing-id"), any(File.class), any(AbstractInputStreamContent.class))).thenReturn(updateReq);
        when(updateReq.setFields(anyString())).thenReturn(updateReq);
        when(updateReq.execute()).thenReturn(updated);

        DriveAppDataPublisher publisher = new DriveAppDataPublisher(enabledProps(), () -> drive);
        DriveAppDataPublisher.PublishResult result = publisher.publish(new byte[]{5, 6, 7, 8});

        assertEquals("existing-id", result.fileId());
        assertEquals("cafebabe", result.md5Checksum());
        assertEquals(64L, result.bytes());
        verify(files).update(eq("existing-id"), any(File.class), any(AbstractInputStreamContent.class));
        verify(files, never()).create(any(File.class), any(AbstractInputStreamContent.class));
    }

    @Test
    void disabledWithoutCredentialsReturnsFalseForIsConfigured() {
        MobileSyncProperties props = new MobileSyncProperties();
        props.setEnabled(false);
        DriveAppDataPublisher publisher = new DriveAppDataPublisher(props);
        assertFalse(publisher.isConfigured());
    }

    @Test
    void asyncPublishIsolatesDriveOutageWithoutThrowing() throws Exception {
        SnapshotAssembler assembler = mock(SnapshotAssembler.class);
        DriveAppDataPublisher publisher = mock(DriveAppDataPublisher.class);
        MobileSyncProperties props = enabledProps();

        when(publisher.isConfigured()).thenReturn(true);
        when(assembler.assemble()).thenReturn(PosyncCryptoPackerTest.buildSampleSnapshot());
        when(publisher.publish(any())).thenThrow(new IOException("Simulated Drive unreachable"));

        MobileSyncService service = new MobileSyncService(assembler, publisher, props);
        assertDoesNotThrow(service::publishAsyncIfEnabled);
        // Wait briefly for async task completion to verify no uncaught crash
        Thread.sleep(200);
        verify(publisher, atMostOnce()).publish(any());
    }
}
