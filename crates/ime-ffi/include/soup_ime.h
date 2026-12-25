/* soup-ime 内核 C ABI。所有返回的字符串/缓冲区都要用对应的 free 函数释放。线程：单线程使用。 */
#ifndef SOUP_IME_H
#define SOUP_IME_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct SoupEngine SoupEngine;

/* X11/Rime 修饰键掩码 */
#define SOUP_MOD_SHIFT   (1u << 0)
#define SOUP_MOD_LOCK    (1u << 1)
#define SOUP_MOD_CONTROL (1u << 2)
#define SOUP_MOD_ALT     (1u << 3)
#define SOUP_MOD_SUPER   (1u << 26)
#define SOUP_MOD_RELEASE (1u << 30)

/* config_path 可为 NULL（使用平台默认 soup-ime.toml）。use_mock 为 true 时不加载 librime。
 * 失败返回 NULL，可用 soup_last_error() 取原因。 */
SoupEngine *soup_engine_new(const char *config_path, bool use_mock);
void soup_engine_free(SoupEngine *engine);
char *soup_last_error(void);

/* 实际加载的 librime 的版本和路径（一行文字）；未初始化或 mock 时返回 NULL，用 soup_string_free 释放。 */
char *soup_rime_describe(void);

/* 热路径：处理一个按键（keysym 为 X11 keysym），返回是否被输入法消费。
 * 即使返回 false，仍需在透传前通过 soup_engine_take_commit 取出本次提交。 */
bool soup_engine_process_key(SoupEngine *engine, uint32_t keysym, uint32_t modifiers);
/* 失焦时调用，清空组合。 */
void soup_engine_reset(SoupEngine *engine);

/* 上一次按键产生的上屏文字；没有则返回 NULL。取走后清空。 */
char *soup_engine_take_commit(SoupEngine *engine);
/* 当前预编辑；没有则返回 NULL。cursor 为 UTF-8 字节偏移。 */
char *soup_engine_preedit(const SoupEngine *engine, uint32_t *cursor_bytes);
uint32_t soup_engine_candidate_count(const SoupEngine *engine);
char *soup_engine_candidate_text(const SoupEngine *engine, uint32_t index);
/* 当前方案名、方案 id 与中/英状态 */
char *soup_engine_schema_name(const SoupEngine *engine);
char *soup_engine_schema_id(const SoupEngine *engine);
bool soup_engine_ascii_mode(const SoupEngine *engine);

/* 渲染候选窗为预乘 BGRA（CoreGraphics: premultipliedFirst | byteOrder32Little）。
 * 无候选时返回 NULL。返回缓冲区大小为 (*width) * (*height) * 4。 */
uint8_t *soup_engine_render_bgra(SoupEngine *engine, float scale, uint32_t *width, uint32_t *height);

/* 延迟打点：平台壳在预编辑已发送、候选窗已上屏时各调用一次，然后由内核记录。 */
void soup_engine_mark_preedit_sent(SoupEngine *engine);
void soup_engine_mark_candidates_presented(SoupEngine *engine);
char *soup_engine_latency_report(const SoupEngine *engine);

/* 向 path 追加延迟汇总（默认每 200 键一次，无键值或时间戳）。path 为 NULL 关闭。 */
bool soup_engine_set_latency_log(SoupEngine *engine, const char *path);

/* 把 src_dir 下（含 vendor 子目录）的 yaml 同步到 Rime 用户目录；返回写入文件数，失败 -1。
 * 需在 soup_engine_new 之前调用（部署在 soup_engine_new 里进行）。 */
int32_t soup_install_shared_config(const char *src_dir, const char *user_dir);

void soup_string_free(char *s);
void soup_buffer_free(uint8_t *buf, size_t len);

#ifdef __cplusplus
}
#endif
#endif
