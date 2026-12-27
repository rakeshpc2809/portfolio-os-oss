package com.portfolioos.core.persistence;

import java.sql.Connection;
import java.sql.SQLException;
import java.sql.Statement;

/**
 * Helper for SQLite write transactions using BEGIN IMMEDIATE to prevent
 * 0.00s SQLITE_BUSY deferred-to-write lock upgrade failures under WAL mode.
 */
public final class SqliteTx {

    private SqliteTx() {}

    @FunctionalInterface
    public interface SqlConsumer {
        void accept(Connection conn) throws Exception;
    }

    public static void runImmediate(Connection conn, SqlConsumer work) throws SQLException {
        boolean wasAutoCommit = conn.getAutoCommit();
        if (!wasAutoCommit) {
            conn.setAutoCommit(true);
        }
        try (Statement stmt = conn.createStatement()) {
            stmt.execute("BEGIN IMMEDIATE");
        }
        try {
            work.accept(conn);
            try (Statement stmt = conn.createStatement()) {
                stmt.execute("COMMIT");
            }
        } catch (Exception e) {
            try (Statement stmt = conn.createStatement()) {
                stmt.execute("ROLLBACK");
            } catch (SQLException suppressed) {
                e.addSuppressed(suppressed);
            }
            if (e instanceof SQLException sqlEx) {
                throw sqlEx;
            }
            if (e instanceof RuntimeException runtimeEx) {
                throw runtimeEx;
            }
            throw new RuntimeException(e);
        } finally {
            if (!wasAutoCommit) {
                conn.setAutoCommit(false);
            }
        }
    }
}
