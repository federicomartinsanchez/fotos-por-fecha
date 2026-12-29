#include <stdint.h>
#include <stddef.h>
// Handles are owned by one serial queue. All callbacks are synchronous.
// Strings are borrowed only for the duration of a callback.
typedef uint8_t (*FPProgress)(void *,size_t,size_t);
typedef void (*Failure)(void *,const char *);
typedef void (*Visit)(void *,size_t,const char *,const char *,uint8_t,uint8_t,const char *);
void *fp_scan(const char *,void *,FPProgress,Failure);
void fp_assign(void *,const size_t *,size_t,uint16_t,uint16_t);
void fp_move(void *,uint8_t images,uint8_t videos,void *,FPProgress);
void fp_rows(const void *,void *,Visit);
void fp_free(void *);
