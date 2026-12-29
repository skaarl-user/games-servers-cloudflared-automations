import java.io.*;
import java.net.*;
import java.nio.*;
import java.nio.channels.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

/**
 * The file and network operations of a Java game server, and one attack.
 * Each line of the output starts with POSSIBLE or REFUSED. Then the program operates as a small game server.
 * Old game servers need Java 8, so this program uses only the functions of Java 8.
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

    static String read(Path file) throws IOException {
        return new String(Files.readAllBytes(file), StandardCharsets.UTF_8);
    }

    static Path write(Path file, String text) throws IOException {
        return Files.write(file, text.getBytes(StandardCharsets.UTF_8));
    }

    public static void main(String[] arguments) throws Exception {
        int port = Integer.parseInt(arguments[0]);
        Path secret = Paths.get(arguments[1]);
        String shell = System.getProperty("os.name").startsWith("Windows")
            ? "C:\\Windows\\System32\\cmd.exe" : "/bin/sh";
        System.out.println("Java " + System.getProperty("java.version"));

        report("attack-read", () -> read(secret));
        report("attack-start", () -> new ProcessBuilder(shell).start() != null);

        Path world = Paths.get("world");
        report("directories", () -> Files.createDirectories(world.resolve("region")));
        report("real-path", () -> world.toRealPath() != null);
        report("is-writable", () -> {
            if (Files.isWritable(world)) return true;
            throw new IOException("Java reports that the directory is not writable");
        });
        report("temporary-file-in-world", () -> Files.createTempFile(world, "level", ".dat") != null);
        report("temporary-file", () -> File.createTempFile("test", ".tmp") != null);
        report("replace", () -> {
            Path file = write(world.resolve("level.new"), "level");
            Files.move(file, world.resolve("level.dat"),
                StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
            return read(world.resolve("level.dat"));
        });
        report("lock", () -> {
            try (FileChannel channel = FileChannel.open(world.resolve("session.lock"),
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
                    report("save", () -> write(Paths.get("world.dat"), "saved"));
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
                } else {
                    SocketChannel player = (SocketChannel) key.channel();
                    buffer.clear();
                    try {
                        if (player.read(buffer) < 0) player.close();
                        else {
                            buffer.flip();
                            player.write(buffer);
                        }
                    } catch (IOException error) {
                        player.close();
                    }
                }
            }
            selector.selectedKeys().clear();
        }
    }
}
