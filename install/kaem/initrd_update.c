#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

#define EXT2_SUPER_OFFSET 1024
#define EXT2_BLOCK_SIZE 1024
#define INIT_DIRECT_BLOCKS 12
#define INIT_BLOCKS 256
#define INIT_MAX_SIZE (EXT2_BLOCK_SIZE * INIT_BLOCKS)

static unsigned int get_u32(const unsigned char *data) {
    return (unsigned int)data[0]
        | ((unsigned int)data[1] << 8)
        | ((unsigned int)data[2] << 16)
        | ((unsigned int)data[3] << 24);
}

static unsigned short get_u16(const unsigned char *data) {
    return (unsigned short)(data[0] | ((unsigned short)data[1] << 8));
}

static int read_at(int fd, int offset, unsigned char *buffer, int size) {
    if (lseek(fd, offset, SEEK_SET) != offset) return 0;
    return read(fd, buffer, size) == size;
}

static int write_at(int fd, int offset, unsigned char *buffer, int size) {
    if (lseek(fd, offset, SEEK_SET) != offset) return 0;
    return write(fd, buffer, size) == size;
}

static int read_inode_number(const char *path) {
    int fd = open(path, O_RDONLY, 0);
    int value = 0;
    char c;
    if (fd < 0) return 0;
    while (read(fd, &c, 1) == 1) {
        if (c < '0' || c > '9') break;
        value = value * 10 + c - '0';
    }
    close(fd);
    return value;
}

int main(int argc, char **argv) {
    unsigned char super[1024];
    unsigned char group_desc[32];
    unsigned char inode[128];
    unsigned char indirect[EXT2_BLOCK_SIZE];
    unsigned char buffer[EXT2_BLOCK_SIZE];
    unsigned char elf_header[20];
    int image_fd;
    int init_fd;
    int inode_number;
    int block_size;
    int inode_size;
    int inodes_per_group;
    int first_data_block;
    int group_number;
    int inode_index;
    int group_desc_offset;
    int inode_table_block;
    int inode_offset;
    int init_size;
    int block_count;
    int indirect_block;
    int i;

    if (argc != 4) {
        fprintf(stderr, "usage: initrd-update IMAGE INIT INODE-FILE\n");
        return 1;
    }
    inode_number = read_inode_number(argv[3]);
    if (inode_number < 1) {
        fprintf(stderr, "invalid initrd inode number\n");
        return 1;
    }
    image_fd = open(argv[1], O_RDWR, 0);
    init_fd = open(argv[2], O_RDONLY, 0);
    if (image_fd < 0 || init_fd < 0) {
        fprintf(stderr, "could not open initrd or init executable\n");
        return 1;
    }
    init_size = lseek(init_fd, 0, SEEK_END);
    if (init_size < 1 || init_size > INIT_MAX_SIZE) {
        fprintf(stderr, "init executable exceeds the reserved initrd space\n");
        return 1;
    }
    if (!read_at(init_fd, 0, elf_header, sizeof(elf_header))
        || elf_header[0] != 0x7f || elf_header[1] != 'E'
        || elf_header[2] != 'L' || elf_header[3] != 'F'
        || elf_header[4] != 1 || elf_header[5] != 1
        || get_u16(elf_header + 18) != 3) {
        fprintf(stderr, "init executable is not a little-endian i386 ELF\n");
        return 1;
    }
    if (!read_at(image_fd, EXT2_SUPER_OFFSET, super, sizeof(super))
        || get_u16(super + 56) != 0xEF53) {
        fprintf(stderr, "invalid ext2 initrd template\n");
        return 1;
    }
    if (get_u32(super + 24) > 2) {
        fprintf(stderr, "unsupported initrd ext2 block size\n");
        return 1;
    }
    block_size = 1024 << get_u32(super + 24);
    inode_size = get_u16(super + 88);
    inodes_per_group = get_u32(super + 40);
    first_data_block = get_u32(super + 20);
    if (block_size != EXT2_BLOCK_SIZE || inode_size != sizeof(inode)
        || inodes_per_group < 1) {
        fprintf(stderr, "unexpected initrd ext2 layout\n");
        return 1;
    }

    group_number = (inode_number - 1) / inodes_per_group;
    inode_index = (inode_number - 1) % inodes_per_group;
    group_desc_offset = (first_data_block + 1) * block_size + group_number * 32;
    if (!read_at(image_fd, group_desc_offset, group_desc, sizeof(group_desc))) {
        fprintf(stderr, "could not read initrd group descriptor\n");
        return 1;
    }
    inode_table_block = get_u32(group_desc + 8);
    inode_offset = inode_table_block * block_size + inode_index * inode_size;
    if (!read_at(image_fd, inode_offset, inode, sizeof(inode))) {
        fprintf(stderr, "could not read initrd inode\n");
        return 1;
    }
    if (get_u32(inode + 4) < INIT_MAX_SIZE) {
        fprintf(stderr, "initrd inode does not have enough reserved space\n");
        return 1;
    }

    indirect_block = get_u32(inode + 40 + INIT_DIRECT_BLOCKS * 4);
    if (indirect_block == 0
        || !read_at(image_fd, indirect_block * block_size,
                    indirect, sizeof(indirect))) {
        fprintf(stderr, "initrd reserved inode has no indirect block\n");
        return 1;
    }

    block_count = INIT_BLOCKS;
    for (i = 0; i < block_count; i++) {
        int data_block;
        int source_offset = i * block_size;
        int chunk = init_size - source_offset;
        int j;
        if (i < INIT_DIRECT_BLOCKS) {
            data_block = get_u32(inode + 40 + i * 4);
        } else {
            data_block = get_u32(indirect + (i - INIT_DIRECT_BLOCKS) * 4);
        }
        if (data_block == 0) {
            fprintf(stderr, "initrd reserved inode has no data block\n");
            return 1;
        }
        if (chunk < 0) chunk = 0;
        if (chunk > block_size) chunk = block_size;
        if (chunk > 0
            && !read_at(init_fd, source_offset, buffer, chunk)) {
            fprintf(stderr, "could not read init executable\n");
            return 1;
        }
        for (j = chunk; j < block_size; j++) buffer[j] = 0;
        if (!write_at(image_fd, data_block * block_size, buffer, block_size)) {
            fprintf(stderr, "could not copy init executable into initrd\n");
            return 1;
        }
    }
    if (!read_at(image_fd, get_u32(inode + 40) * block_size,
                 buffer, sizeof(elf_header))
        || memcmp(buffer, elf_header, sizeof(elf_header)) != 0) {
        fprintf(stderr, "initrd init executable write verification failed\n");
        return 1;
    }
    close(init_fd);
    close(image_fd);
    return 0;
}
