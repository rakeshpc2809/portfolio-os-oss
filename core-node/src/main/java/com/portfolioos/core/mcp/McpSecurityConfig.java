package com.portfolioos.core.mcp;

import io.modelcontextprotocol.server.transport.DefaultServerTransportSecurityValidator;
import io.modelcontextprotocol.server.transport.ServerTransportSecurityValidator;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;

import java.util.ArrayList;
import java.util.List;

/**
 * Hardens the Spring AI 2.0 MCP HTTP transport with explicit host/origin validation.
 * Never uses NOOP validation so Tailscale or local clients cannot bypass origin checks.
 */
@Configuration
public class McpSecurityConfig {

    @Bean
    public ServerTransportSecurityValidator mcpTransportSecurityValidator(
        @Value("${mcp.allowed-host:}") String extraHost,
        @Value("${mcp.allowed-origin:}") String extraOrigin
    ) {
        List<String> hosts = new ArrayList<>(List.of("127.0.0.1:8080", "localhost:8080"));
        List<String> origins = new ArrayList<>(List.of("http://127.0.0.1:8080", "http://localhost:8080"));

        if (extraHost != null && !extraHost.isBlank()) {
            hosts.add(extraHost.trim());
        }
        if (extraOrigin != null && !extraOrigin.isBlank()) {
            origins.add(extraOrigin.trim());
        }

        return DefaultServerTransportSecurityValidator.builder()
            .allowedHosts(hosts)
            .allowedOrigins(origins)
            .build();
    }
}
