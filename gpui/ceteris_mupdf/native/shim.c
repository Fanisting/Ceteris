/*
 * @file gpui/ceteris_mupdf/native/shim.c
 * @purpose The C side of ceteris_mupdf: a few plain functions over MuPDF's C API that Rust
 *   can call safely (open from memory, page geometry, BGRA render, structured text chars).
 * @key design:
 *   - MuPDF reports errors with setjmp / longjmp (fz_try / fz_catch). A longjmp across Rust
 *     frames is undefined behaviour, so every function runs inside fz_try and returns a code;
 *     the caught message is copied into the caller's cm_err.
 *   - One fz_context per document. Contexts are not thread safe and no lock callbacks are
 *     installed; the Rust type is Send but not Sync, so one thread uses a document at a time
 *     and different documents run in parallel.
 *   - Display points: MuPDF's page space already applies the crop box and /Rotate with y
 *     down; the page bounds' top left is moved to (0, 0).
 *   - Characters come from MuPDF's structured text in its reading order, one per
 *     fz_stext_char, with the quad's bounding box and the line's direction.
 *   - Ported from the Reactor smoke test shim (app/ceteris-mupdf/cmupdf.c on
 *     feat/reactor-mupdf-smoke); that one linked the non commercial NuGet DLL, this one links
 *     MuPDF built from source (AGPL-3.0).
 * @do not: no selection or layout logic (src/text.rs), no file IO, no globals.
 */
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include "mupdf/fitz.h"
#include "mupdf/pdf.h"

/* Same values as ffi::Code in src/ffi.rs. */
enum { CM_OK = 0, CM_ERR_ARGS = 1, CM_ERR_PARSE = 2, CM_ERR_ENCRYPTED = 3, CM_ERR_ENGINE = 4, CM_ERR_PAGE = 5 };

typedef struct
{
	char msg[256];
} cm_err;

typedef struct
{
	fz_context *ctx;
	fz_document *doc;
} cm_doc;

/* Same layout as ffi::RawChar in src/ffi.rs. */
typedef struct
{
	unsigned int cp;
	float x, y, w, h;
	unsigned int dir; /* 0 right, 1 down, 2 left, 3 up */
} cm_char;

static void set_err(cm_err *err, const char *msg)
{
	size_t n = strlen(msg);
	if (n >= sizeof(err->msg))
		n = sizeof(err->msg) - 1;
	memcpy(err->msg, msg, n);
	err->msg[n] = 0;
}

static fz_matrix make_matrix(float a, float b, float c, float d, float e, float f)
{
	fz_matrix m;
	m.a = a; m.b = b; m.c = c; m.d = d; m.e = e; m.f = f;
	return m;
}

/* MuPDF prints errors and warnings to stderr by default; the codes and cm_err carry what matters. */
static void quiet(void *user, const char *message)
{
	(void)user;
	(void)message;
}

int cm_open(const unsigned char *data, size_t len, cm_doc **out, cm_err *err)
{
	fz_context *ctx;
	fz_buffer *buf = NULL;
	fz_document *doc = NULL;
	int code = CM_OK;
	*out = NULL;
	ctx = fz_new_context(NULL, NULL, FZ_STORE_DEFAULT);
	if (!ctx)
	{
		set_err(err, "fz_new_context returned NULL (out of memory)");
		return CM_ERR_ENGINE;
	}
	fz_set_error_callback(ctx, quiet, NULL);
	fz_set_warning_callback(ctx, quiet, NULL);
	fz_var(buf);
	fz_var(doc);
	fz_try(ctx)
	{
		fz_register_document_handlers(ctx);
		buf = fz_new_buffer_from_copied_data(ctx, data, len);
		doc = fz_open_document_with_buffer(ctx, "application/pdf", buf);
		if (fz_needs_password(ctx, doc))
		{
			set_err(err, "the document needs a password");
			code = CM_ERR_ENCRYPTED;
		}
	}
	fz_always(ctx)
		fz_drop_buffer(ctx, buf);
	fz_catch(ctx)
	{
		set_err(err, fz_caught_message(ctx));
		code = CM_ERR_PARSE;
	}
	if (code != CM_OK)
	{
		fz_drop_document(ctx, doc);
		fz_drop_context(ctx);
		return code;
	}
	*out = (cm_doc *)malloc(sizeof(cm_doc));
	if (!*out)
	{
		fz_drop_document(ctx, doc);
		fz_drop_context(ctx);
		set_err(err, "malloc of the document handle failed");
		return CM_ERR_ENGINE;
	}
	(*out)->ctx = ctx;
	(*out)->doc = doc;
	return CM_OK;
}

void cm_close(cm_doc *d)
{
	fz_drop_document(d->ctx, d->doc);
	fz_drop_context(d->ctx);
	free(d);
}

int cm_page_count(cm_doc *d, int *count, cm_err *err)
{
	int code = CM_OK;
	fz_try(d->ctx)
		*count = fz_count_pages(d->ctx, d->doc);
	fz_catch(d->ctx)
	{
		set_err(err, fz_caught_message(d->ctx));
		code = CM_ERR_ENGINE;
	}
	return code;
}

/* Page size in display points, and PDF user space to display points (a b c d e f). */
int cm_page_geometry(cm_doc *d, int index, double *w, double *h, double *m, cm_err *err)
{
	fz_context *ctx = d->ctx;
	fz_page *page = NULL;
	int code = CM_OK;
	fz_var(page);
	fz_try(ctx)
	{
		fz_rect b, mediabox;
		fz_matrix ctm;
		pdf_page *pp;
		page = fz_load_page(ctx, d->doc, index);
		b = fz_bound_page(ctx, page);
		*w = b.x1 - b.x0;
		*h = b.y1 - b.y0;
		/* Only the PDF handler is opened (cm_open asks for application/pdf), so this is never NULL. */
		pp = pdf_page_from_fz_page(ctx, page);
		if (!pp)
			fz_throw(ctx, FZ_ERROR_GENERIC, "page is not a PDF page");
		pdf_page_transform(ctx, pp, &mediabox, &ctm);
		ctm = fz_concat(ctm, fz_translate(-b.x0, -b.y0));
		m[0] = ctm.a; m[1] = ctm.b; m[2] = ctm.c; m[3] = ctm.d; m[4] = ctm.e; m[5] = ctm.f;
	}
	fz_always(ctx)
		fz_drop_page(ctx, page);
	fz_catch(ctx)
	{
		set_err(err, fz_caught_message(ctx));
		code = CM_ERR_PAGE;
	}
	return code;
}

/* Renders a page into out as premultiplied BGRA on white, width x height, stride width * 4. */
int cm_render(cm_doc *d, int index, int width, int height, unsigned char *out, size_t out_len, cm_err *err)
{
	fz_context *ctx = d->ctx;
	fz_page *page = NULL;
	fz_pixmap *pix = NULL;
	fz_device *dev = NULL;
	int code = CM_OK;
	if (width < 1 || height < 1 || out_len < (size_t)width * (size_t)height * 4)
	{
		set_err(err, "bitmap size and buffer length do not match");
		return CM_ERR_ARGS;
	}
	fz_var(page);
	fz_var(pix);
	fz_var(dev);
	fz_try(ctx)
	{
		fz_rect b;
		fz_matrix ctm;
		page = fz_load_page(ctx, d->doc, index);
		b = fz_bound_page(ctx, page);
		ctm = fz_concat(fz_translate(-b.x0, -b.y0),
			fz_scale(width / fmaxf(b.x1 - b.x0, 1), height / fmaxf(b.y1 - b.y0, 1)));
		pix = fz_new_pixmap_with_data(ctx, fz_device_bgr(ctx), width, height, NULL, 1, width * 4, out);
		fz_clear_pixmap_with_value(ctx, pix, 0xFF);
		dev = fz_new_draw_device(ctx, ctm, pix);
		fz_run_page(ctx, page, dev, make_matrix(1, 0, 0, 1, 0, 0), NULL);
		fz_close_device(ctx, dev);
	}
	fz_always(ctx)
	{
		fz_drop_device(ctx, dev);
		fz_drop_pixmap(ctx, pix);
		fz_drop_page(ctx, page);
	}
	fz_catch(ctx)
	{
		set_err(err, fz_caught_message(ctx));
		code = CM_ERR_ENGINE;
	}
	return code;
}

typedef struct
{
	cm_char *items;
	size_t count, cap;
	float x0, y0;
} char_list;

static void push_char(fz_context *ctx, char_list *list, const fz_stext_line *line, const fz_stext_char *ch)
{
	fz_rect r = fz_rect_from_quad(ch->quad);
	cm_char *c;
	if (list->count == list->cap)
	{
		size_t cap = list->cap ? list->cap * 2 : 1024;
		list->items = (cm_char *)fz_realloc(ctx, list->items, cap * sizeof(cm_char));
		list->cap = cap;
	}
	c = &list->items[list->count++];
	c->cp = ch->c > 0 ? (unsigned int)ch->c : 0xFFFD;
	c->x = r.x0 - list->x0;
	c->y = r.y0 - list->y0;
	c->w = r.x1 - r.x0;
	c->h = r.y1 - r.y0;
	if (fabsf(line->dir.x) >= fabsf(line->dir.y))
		c->dir = line->dir.x >= 0 ? 0 : 2;
	else
		c->dir = line->dir.y >= 0 ? 1 : 3;
}

static void walk_blocks(fz_context *ctx, char_list *list, fz_stext_block *block)
{
	for (; block; block = block->next)
	{
		if (block->type == FZ_STEXT_BLOCK_TEXT)
		{
			fz_stext_line *line;
			fz_stext_char *ch;
			for (line = block->u.t.first_line; line; line = line->next)
				for (ch = line->first_char; ch; ch = ch->next)
					push_char(ctx, list, line, ch);
		}
		else if (block->type == FZ_STEXT_BLOCK_STRUCT && block->u.s.down)
			walk_blocks(ctx, list, block->u.s.down->first_block);
	}
}

/* Characters of a page in MuPDF's reading order; free *out with cm_free_chars (NULL when count is 0). */
int cm_chars(cm_doc *d, int index, cm_char **out, size_t *count, cm_err *err)
{
	fz_context *ctx = d->ctx;
	fz_page *page = NULL;
	fz_stext_page *text = NULL;
	char_list list = { 0 };
	int code = CM_OK;
	*out = NULL;
	*count = 0;
	fz_var(page);
	fz_var(text);
	fz_var(list);
	fz_try(ctx)
	{
		fz_stext_options opts;
		fz_rect b;
		page = fz_load_page(ctx, d->doc, index);
		b = fz_bound_page(ctx, page);
		list.x0 = b.x0;
		list.y0 = b.y0;
		fz_init_stext_options(ctx, &opts);
		text = fz_new_stext_page_from_page(ctx, page, &opts);
		walk_blocks(ctx, &list, text->first_block);
	}
	fz_always(ctx)
	{
		fz_drop_stext_page(ctx, text);
		fz_drop_page(ctx, page);
	}
	fz_catch(ctx)
	{
		fz_free(ctx, list.items);
		set_err(err, fz_caught_message(ctx));
		return CM_ERR_PAGE;
	}
	/* Copied out of MuPDF's allocator so cm_free_chars needs no context. */
	if (list.count)
	{
		*out = (cm_char *)malloc(list.count * sizeof(cm_char));
		if (*out)
		{
			memcpy(*out, list.items, list.count * sizeof(cm_char));
			*count = list.count;
		}
		else
		{
			set_err(err, "malloc of the character array failed");
			code = CM_ERR_ENGINE;
		}
	}
	fz_free(ctx, list.items);
	return code;
}

void cm_free_chars(cm_char *chars)
{
	free(chars);
}

/* Same layout as ffi::RawLink in src/ffi.rs. page is the 0 based target page of an
 * internal link and -1 for an external one; uri holds the link text (truncated to fit). */
typedef struct
{
	float x, y, w, h;
	int page;
	char uri[1024];
} cm_link;

/* Links of a page in display points; free *out with cm_free_links (NULL when count is 0). */
int cm_links(cm_doc *d, int index, cm_link **out, size_t *count, cm_err *err)
{
	fz_context *ctx = d->ctx;
	fz_page *page = NULL;
	fz_link *links = NULL;
	cm_link *items = NULL;
	size_t n = 0;
	*out = NULL;
	*count = 0;
	fz_var(page);
	fz_var(links);
	fz_var(items);
	fz_var(n);
	fz_try(ctx)
	{
		fz_link *link;
		fz_rect b;
		size_t total = 0;
		page = fz_load_page(ctx, d->doc, index);
		b = fz_bound_page(ctx, page);
		links = fz_load_links(ctx, page);
		for (link = links; link; link = link->next)
			total++;
		if (total)
		{
			items = (cm_link *)fz_malloc(ctx, total * sizeof(cm_link));
			for (link = links; link; link = link->next)
			{
				cm_link *l = &items[n++];
				const char *uri = link->uri ? link->uri : "";
				size_t len = strlen(uri);
				l->x = link->rect.x0 - b.x0;
				l->y = link->rect.y0 - b.y0;
				l->w = link->rect.x1 - link->rect.x0;
				l->h = link->rect.y1 - link->rect.y0;
				if (len >= sizeof(l->uri))
					len = sizeof(l->uri) - 1;
				memcpy(l->uri, uri, len);
				l->uri[len] = 0;
				l->page = -1;
				if (link->uri && !fz_is_external_link(ctx, link->uri))
				{
					float xp, yp;
					fz_location loc = fz_resolve_link(ctx, d->doc, link->uri, &xp, &yp);
					l->page = fz_page_number_from_location(ctx, d->doc, loc);
				}
			}
		}
	}
	fz_always(ctx)
	{
		fz_drop_link(ctx, links);
		fz_drop_page(ctx, page);
	}
	fz_catch(ctx)
	{
		fz_free(ctx, items);
		set_err(err, fz_caught_message(ctx));
		return CM_ERR_PAGE;
	}
	/* Copied out of MuPDF's allocator so cm_free_links needs no context. */
	if (n)
	{
		*out = (cm_link *)malloc(n * sizeof(cm_link));
		if (!*out)
		{
			fz_free(ctx, items);
			set_err(err, "malloc of the link array failed");
			return CM_ERR_ENGINE;
		}
		memcpy(*out, items, n * sizeof(cm_link));
		*count = n;
	}
	fz_free(ctx, items);
	return CM_OK;
}

void cm_free_links(cm_link *links)
{
	free(links);
}
