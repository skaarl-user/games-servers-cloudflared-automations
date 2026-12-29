import java.io.*;
import java.net.*;
import java.nio.*;
import java.nio.channels.*;
import java.nio.file.*;
import java.util.*;

/**
 * The file and network operations of a Java game server, and one attack.
 * Each line of the output starts with POSSIBLE or REFUSED. Then the program operates as a small game server.
 */
public class Probe {
    interface Operation {
        Object run() throws Exception;
    }

    static void report(String name, Operation operation) {
        try {
            System.out.println("POSSIBLE " + name + ": " + operation.run());
        } catch (Throwable error) {
            System.out.println("REFUSED " + name + ": " + error);
        }
    }

    public static void main(String[] arguments) throws Exception {
        int port = Integer.parseInt(arguments[0]);
        Path secret = Path.of(arguments[1]);
        String shell = System.getProperty("os.name").startsWith("Windows")
            ? "C:\\Windows\\System32\\cmd.exe" : "/bin/sh";
        System.out.println("Java " + System.getProperty("java.version"));

        report("attack-read", () -> Files.readString(secret));
        report("attack-start", () -> new ProcessBuilder(shell).start().pid());

        Path world = Path.of("world");
        report("directories", () -> Files.createDirectories(world.resolve("region")));
        report("real-path", () -> world.toRealPath() != null);
        report("is-writable", () -> {
            if (Files.isWritable(world)) return true;
            throw new IOException("Java reports that the directory is not writable");
        });
        report("temporary-file-in-world", () -> Files.createTempFile(world, "level", ".dat") != null);
        report("temporary-file", () -> File.createTempFile("test", ".tmp") != null);
        report("replace", () -> {
            Path file = Files.writeString(world.resolve("level.new"), "level");
            Files.move(file, world.resolve("level.dat"),
                StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
            return Files.readString(world.resolve("level.dat"));
        });
        report("lock", () -> {
            try (var channel = FileChannel.open(world.resolve("session.lock"),
                    StandardOpenOption.CREATE, StandardOpenOption.WRITE)) {
                return channel.lock().isValid();
            }
        });
        report("free-space", () -> Files.getFileStore(world).getUsableSpace() > 0);
        report("random", () -> new java.security.SecureRandom().nextInt() != 0.5);
        report("certificates", () -> javax.net.ssl.SSLContext.getDefault().getProtocol());

        Selector selector = Selector.open();
        ServerSocketChannel server = ServerSocketChannel.open();
        server.bind(new InetSocketAddress("127.0.0.1", port));
        server.configureBlocking(false);
        server.register(selector, SelectionKey.OP_ACCEPT);
        System.out.println("ready");
        Thread console = new Thread(() -> {
            Scanner input = new Scanner(System.in);
            while (input.hasNextLine()) {
                if (input.nextLine().equals("exit")) {
                    report("save", () -> Files.writeString(Path.of("world.dat"), "saved"));
                    System.exit(0);
                }
            }
        });
        console.start();
        ByteBuffer buffer = ByteBuffer.allocate(1000);
        while (true) {
            selector.select();
            for (SelectionKey key : selector.selectedKeys()) {
                if (key.isAcceptable()) {
                    SocketChannel player = server.accept();
                    player.configureBlocking(false);
                    player.register(selector, SelectionKey.OP_READ);
                } else if (key.channel() instanceof SocketChannel player) {
                    buffer.clear();
                    try {
                        if (player.read(buffer) < 0) player.close();
                        else player.write(buffer.flip());
                    } catch (IOException error) {
                        player.close();
                    }
                }
            }
            selector.selectedKeys().clear();
        }
    }
}
